// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Headless checks shared by the three spike CLAPs.
//!
//! Usage: `lethalis-spike-probe <name> <path.clap>`

use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{
    NoteExpressionEvent, NoteExpressionType, NoteOnEvent, ParamValueEvent,
};
use clack_host::events::io::{EventBuffer, InputEvents, OutputEvents};
use clack_host::prelude::*;
use clack_host::process::audio_buffers::{
    AudioPortBuffer, AudioPortBufferType, AudioPorts, InputAudioBuffers,
};
use std::env;
use std::path::Path;
use std::process::ExitCode;

const SAMPLE_RATE: f64 = 48_000.0;
const BLOCK: usize = 128;
const TUNE_BLOCK: usize = 4096;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let name = args.next().unwrap_or_else(|| "plugin".to_string());
    let Some(path) = args.next() else {
        eprintln!("usage: lethalis-spike-probe <name> <path.clap>");
        return ExitCode::from(2);
    };
    match probe(&name, Path::new(&path)) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{name}: {error}");
            ExitCode::from(1)
        }
    }
}

fn probe(name: &str, path: &Path) -> Result<String, String> {
    let entry = unsafe { PluginEntry::load(path) }.map_err(|error| format!("load: {error}"))?;
    let host = HostInfo::new(
        "Lethalis spike probe",
        "Nerpson",
        "https://gitlab.com/Nerpson/lethalis",
        "0.0.0",
    )
    .map_err(|error| error.to_string())?;
    let factory = entry.get_plugin_factory().ok_or("no plugin factory")?;
    let descriptor = factory.plugin_descriptor(0).ok_or("no plugin descriptor")?;
    let id = descriptor.id().ok_or("plugin id")?.to_owned();
    let mut instance =
        PluginInstance::<()>::new(|_| (), |_| (), &entry, &id, &host).map_err(|error| {
            format!("instantiate {}: {error}", id.to_string_lossy())
        })?;

    let gain_id = gain_param_id(&mut instance)?;

    let (accurate, note, ratio) = with_audio(&mut instance, |processor| {
        let accurate = sample_accurate(processor, gain_id)?;
        processor.reset();
        let note = note_makes_sound(processor, gain_id)?;
        processor.reset();
        let ratio = tuning_ratio(processor, gain_id)?;
        Ok((accurate, note, ratio))
    })?;

    let saved = save_state(&mut instance)?;
    with_audio(&mut instance, |processor| {
        let mut events = EventBuffer::with_capacity(1);
        events.push(&ParamValueEvent::new(0, gain_id, Pckn::match_all(), 0.0));
        let _ = render(processor, BLOCK, &events)?;
        Ok(())
    })?;
    load_state(&mut instance, &saved)?;
    let restored = with_audio(&mut instance, |processor| {
        let mut events = EventBuffer::with_capacity(1);
        events.push(&NoteOnEvent::new(0, pckn(69), 1.0));
        render(processor, BLOCK, &events)
    })?;
    let state_ok = peak(&restored) > 0.2;

    Ok(format!(
        "{name}\tid={}\tsample_accurate={accurate}\tnote={note}\ttuning_ratio={ratio:.3}\tstate={state_ok}\tstate_bytes={}",
        id.to_string_lossy(),
        saved.len()
    ))
}

fn gain_param_id(instance: &mut PluginInstance<()>) -> Result<ClapId, String> {
    let mut handle = instance.plugin_handle();
    let params = handle
        .get_extension::<PluginParams>()
        .ok_or("no params extension")?;
    let count = params.count(&handle);
    let mut buffer = ParamInfoBuffer::new();
    for index in 0..count {
        let Some(info) = params.get_info(&handle, index, &mut buffer) else {
            continue;
        };
        let name = String::from_utf8_lossy(info.name);
        if name.to_ascii_lowercase().contains("gain") {
            return Ok(info.id);
        }
    }
    Err(format!("no Gain parameter among {count}"))
}

fn with_audio<T>(
    instance: &mut PluginInstance<()>,
    body: impl FnOnce(&mut StartedPluginAudioProcessor<()>) -> Result<T, String>,
) -> Result<T, String> {
    let stopped = instance
        .activate(
            |_, _| (),
            PluginAudioConfiguration {
                sample_rate: SAMPLE_RATE,
                min_frames_count: 1,
                max_frames_count: TUNE_BLOCK as u32,
            },
        )
        .map_err(|error| format!("activate: {error}"))?;
    let mut started = stopped
        .start_processing()
        .map_err(|_| "start_processing failed".to_string())?;
    let result = body(&mut started);
    let stopped = started.stop_processing();
    instance.deactivate(stopped);
    result
}

fn sample_accurate(
    processor: &mut StartedPluginAudioProcessor<()>,
    gain_id: ClapId,
) -> Result<bool, String> {
    let mut events = EventBuffer::with_capacity(4);
    events.push(&ParamValueEvent::new(0, gain_id, Pckn::match_all(), 0.0));
    events.push(&NoteOnEvent::new(0, pckn(69), 1.0));
    events.push(&ParamValueEvent::new(64, gain_id, Pckn::match_all(), 1.0));
    let output = render(processor, BLOCK, &events)?;
    Ok(peak(&output[..64]) < 0.02 && peak(&output[64..]) > 0.2)
}

fn note_makes_sound(
    processor: &mut StartedPluginAudioProcessor<()>,
    gain_id: ClapId,
) -> Result<bool, String> {
    let mut events = EventBuffer::with_capacity(2);
    events.push(&ParamValueEvent::new(0, gain_id, Pckn::match_all(), 1.0));
    events.push(&NoteOnEvent::new(0, pckn(69), 1.0));
    let output = render(processor, BLOCK, &events)?;
    Ok(peak(&output) > 0.2)
}

fn tuning_ratio(
    processor: &mut StartedPluginAudioProcessor<()>,
    gain_id: ClapId,
) -> Result<f64, String> {
    let mut plain = EventBuffer::with_capacity(2);
    plain.push(&ParamValueEvent::new(0, gain_id, Pckn::match_all(), 1.0));
    plain.push(&NoteOnEvent::new(0, pckn(69), 1.0));
    let base = render(processor, TUNE_BLOCK, &plain)?;
    let mut bent = EventBuffer::with_capacity(1);
    bent.push(&NoteExpressionEvent::new(
        0,
        pckn(69),
        NoteExpressionType::Tuning,
        12.0,
    ));
    let up = render(processor, TUNE_BLOCK, &bent)?;
    let base_cross = zero_crossings(&base).max(1);
    Ok(f64::from(zero_crossings(&up)) / f64::from(base_cross))
}

fn render(
    processor: &mut StartedPluginAudioProcessor<()>,
    frames: usize,
    events: &EventBuffer,
) -> Result<Vec<f32>, String> {
    let mut left = vec![0.0f32; frames];
    let mut right = vec![0.0f32; frames];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let mut outputs = ports.with_output_buffers([AudioPortBuffer {
        latency: 0,
        channels: AudioPortBufferType::f32_output_only([left.as_mut_slice(), right.as_mut_slice()]),
    }]);
    let inputs = InputAudioBuffers::empty();
    let input_events = InputEvents::from_buffer(events);
    let mut out_events = EventBuffer::with_capacity(8);
    let mut output_events = OutputEvents::from_buffer(&mut out_events);
    processor
        .process(
            &inputs,
            &mut outputs,
            &input_events,
            &mut output_events,
            Some(0),
            None,
        )
        .map_err(|error| format!("process: {error}"))?;
    Ok(left)
}

fn save_state(instance: &mut PluginInstance<()>) -> Result<Vec<u8>, String> {
    let mut handle = instance.plugin_handle();
    let state = handle
        .get_extension::<PluginState>()
        .ok_or("no state extension")?;
    let mut blob = Vec::new();
    state
        .save(&mut handle, &mut blob)
        .map_err(|error| format!("save: {error:?}"))?;
    if blob.is_empty() {
        return Err("state blob is empty".to_string());
    }
    Ok(blob)
}

fn load_state(instance: &mut PluginInstance<()>, blob: &[u8]) -> Result<(), String> {
    let mut handle = instance.plugin_handle();
    let state = handle
        .get_extension::<PluginState>()
        .ok_or("no state extension")?;
    state
        .load(&mut handle, &mut &blob[..])
        .map_err(|error| format!("load: {error:?}"))?;
    Ok(())
}

fn pckn(key: u16) -> Pckn {
    Pckn::new(0u16, 0u16, key, 1u32)
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |max, sample| max.max(sample.abs()))
}

fn zero_crossings(samples: &[f32]) -> u32 {
    samples
        .windows(2)
        .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
        .count() as u32
}
