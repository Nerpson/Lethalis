// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! In-process load of the CLAP shell.
//!
//! Written before the shell. The host reads `com.nerpson.lethalis` and the
//! features `instrument`, `synthesizer`, and `stereo` from the loaded
//! plugin, then `process` fills the buffer with silence. Under
//! `assert_no_alloc` the violation count stays 0.

use std::ffi::CStr;

use clack_extensions::audio_ports::{AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts,
};
use clack_host::events::event_types::NoteOnEvent;
use clack_host::events::io::{EventBuffer, InputEvents, OutputEvents};
use clack_host::prelude::*;
use clack_host::process::audio_buffers::{
    AudioPortBuffer, AudioPortBufferType, AudioPorts, InputAudioBuffers,
};
use clack_plugin::prelude::SinglePluginEntry;
use lethalis_plugin::LethalisPlugin;

const FRAMES: usize = 128;
const SAMPLE_RATE: f64 = 48_000.0;
/// A value `process` must overwrite. Zero would hide a callback that
/// forgot to write.
const SENTINEL: f32 = 0.25;

#[cfg(debug_assertions)]
#[global_allocator]
static TEST_ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[test]
fn the_loaded_plugin_announces_the_product_id_and_features() {
    let entry = load_entry();
    let factory = entry.get_plugin_factory().expect("plugin factory");
    assert_eq!(factory.plugin_count(), 1, "one CLAP plugin");
    let descriptor = factory.plugin_descriptor(0).expect("descriptor");
    let id = descriptor.id().expect("plugin id");
    assert_eq!(id.to_bytes(), b"com.nerpson.lethalis");
    let features: Vec<&[u8]> = descriptor.features().map(CStr::to_bytes).collect();
    assert_eq!(
        features,
        [
            b"instrument".as_slice(),
            b"synthesizer".as_slice(),
            b"stereo".as_slice()
        ]
    );
    assert_eq!(
        descriptor.name().expect("name").to_bytes(),
        lethalis_plugin::identity::PRODUCT_NAME.as_bytes()
    );
    assert_eq!(
        descriptor.vendor().expect("vendor").to_bytes(),
        lethalis_plugin::identity::VENDOR_NAME.as_bytes()
    );

    let host = host_info();
    let mut instance = PluginInstance::<()>::new(|()| (), |()| (), &entry, id, &host)
        .expect("instantiate com.nerpson.lethalis");
    assert_stereo_output(&mut instance);
    assert_clap_note_input(&mut instance);
}

#[test]
fn process_returns_silence_and_does_not_allocate() {
    let entry = load_entry();
    let host = host_info();
    let id = c"com.nerpson.lethalis";
    let mut instance =
        PluginInstance::<()>::new(|()| (), |()| (), &entry, id, &host).expect("instantiate");
    let mut events = EventBuffer::with_capacity(1);
    events.push(&NoteOnEvent::new(
        0,
        Pckn::new(0_u16, 0_u16, 69_u16, 1_u32),
        1.0,
    ));
    let with_note = render(&mut instance, &events);
    assert!(
        with_note.iter().all(|sample| *sample == 0.0),
        "a note must not leave the silent shell"
    );
    let quiet = render(&mut instance, &EventBuffer::new());
    assert!(
        quiet.iter().all(|sample| *sample == 0.0),
        "the next block must stay silent"
    );
    assert!(
        render_f64(&mut instance)
            .iter()
            .all(|sample| *sample == 0.0),
        "a 64-bit block must be silent too"
    );
}

#[cfg(debug_assertions)]
#[test]
fn the_guard_counts_a_box() {
    assert_no_alloc::reset_violation_count();
    let before = assert_no_alloc::violation_count();
    assert_no_alloc::assert_no_alloc(|| {
        let boxed = Box::new(1_u8);
        std::hint::black_box(boxed);
    });
    assert!(
        assert_no_alloc::violation_count() > before,
        "a Box inside the guard must increment the violation count"
    );
}

fn load_entry() -> PluginEntry {
    PluginEntry::load_from_clack::<SinglePluginEntry<LethalisPlugin>>(c"Lethalis.clap")
        .expect("in-process CLAP entry")
}

fn host_info() -> HostInfo {
    HostInfo::new(
        "Lethalis test host",
        "Nerpson",
        "https://gitlab.com/Nerpson/lethalis",
        "0.0.0",
    )
    .expect("host info")
}

fn assert_stereo_output(instance: &mut PluginInstance<()>) {
    let handle = instance.plugin_handle();
    let ports = handle
        .get_extension::<PluginAudioPorts>()
        .expect("audio ports");
    assert_eq!(ports.count(&handle, true), 0, "no audio input");
    assert_eq!(ports.count(&handle, false), 1, "one audio output");
    let mut buffer = AudioPortInfoBuffer::new();
    let port = ports
        .get(&handle, 0, false, &mut buffer)
        .expect("main output");
    assert_eq!(port.channel_count, 2);
    assert!(
        port.flags
            .contains(clack_extensions::audio_ports::AudioPortFlags::IS_MAIN)
    );
    assert_eq!(port.port_type, Some(AudioPortType::STEREO));
}

fn assert_clap_note_input(instance: &mut PluginInstance<()>) {
    let handle = instance.plugin_handle();
    let ports = handle
        .get_extension::<PluginNotePorts>()
        .expect("note ports");
    assert_eq!(ports.count(&handle, true), 1, "one note input");
    assert_eq!(ports.count(&handle, false), 0, "no note output");
    let mut buffer = NotePortInfoBuffer::new();
    let port = ports
        .get(&handle, 0, true, &mut buffer)
        .expect("note input");
    assert_eq!(port.preferred_dialect, Some(NoteDialect::Clap));
    assert!(port.supported_dialects.supports(NoteDialect::Clap));
    assert!(
        !port.supported_dialects.supports(NoteDialect::Midi),
        "the MIDI dialect must not be advertised"
    );
    assert_eq!(port.supported_dialects, NoteDialects::CLAP);
}

fn render_f64(instance: &mut PluginInstance<()>) -> Vec<f64> {
    let stopped = instance
        .activate(
            |(), _main| (),
            PluginAudioConfiguration {
                sample_rate: SAMPLE_RATE,
                min_frames_count: 1,
                max_frames_count: u32::try_from(FRAMES).expect("frame count fits in u32"),
            },
        )
        .expect("activate");
    let mut started = stopped.start_processing().expect("start_processing");
    let mut left = vec![f64::from(SENTINEL); FRAMES];
    let mut right = vec![f64::from(SENTINEL); FRAMES];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    let events = EventBuffer::new();
    let input_events = InputEvents::from_buffer(&events);
    let mut tail = EventBuffer::with_capacity(1);
    let rendered = {
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f64_output_only([
                left.as_mut_slice(),
                right.as_mut_slice(),
            ]),
        }]);
        let mut output_events = OutputEvents::from_buffer(&mut tail);
        guard(|| {
            let status = started
                .process(
                    &inputs,
                    &mut outputs,
                    &input_events,
                    &mut output_events,
                    Some(0),
                    None,
                )
                .expect("process");
            assert_eq!(status, ProcessStatus::Sleep);
        });
        left
    };
    let stopped = started.stop_processing();
    instance.deactivate(stopped);
    assert!(
        right.iter().all(|sample| *sample == 0.0),
        "the wide right channel must be silent"
    );
    rendered
}

fn render(instance: &mut PluginInstance<()>, events: &EventBuffer) -> Vec<f32> {
    let stopped = instance
        .activate(
            |(), _main| (),
            PluginAudioConfiguration {
                sample_rate: SAMPLE_RATE,
                min_frames_count: 1,
                max_frames_count: u32::try_from(FRAMES).expect("frame count fits in u32"),
            },
        )
        .expect("activate");
    let mut started = stopped.start_processing().expect("start_processing");
    let mut left = vec![SENTINEL; FRAMES];
    let mut right = vec![SENTINEL; FRAMES];
    let mut ports = AudioPorts::with_capacity(2, 1);
    let inputs = InputAudioBuffers::empty();
    let input_events = InputEvents::from_buffer(events);
    let mut tail = EventBuffer::with_capacity(1);
    let rendered = {
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only([
                left.as_mut_slice(),
                right.as_mut_slice(),
            ]),
        }]);
        let mut output_events = OutputEvents::from_buffer(&mut tail);
        guard(|| {
            let status = started
                .process(
                    &inputs,
                    &mut outputs,
                    &input_events,
                    &mut output_events,
                    Some(0),
                    None,
                )
                .expect("process");
            assert_eq!(status, ProcessStatus::Sleep);
        });
        left
    };
    let stopped = started.stop_processing();
    instance.deactivate(stopped);
    assert!(
        right.iter().all(|sample| *sample == 0.0),
        "the right channel must be silent"
    );
    rendered
}

fn guard(body: impl FnOnce()) {
    #[cfg(debug_assertions)]
    {
        assert_no_alloc::reset_violation_count();
        let before = assert_no_alloc::violation_count();
        assert_no_alloc::assert_no_alloc(body);
        assert_eq!(
            assert_no_alloc::violation_count(),
            before,
            "process allocated or freed"
        );
    }
    #[cfg(not(debug_assertions))]
    body();
}
