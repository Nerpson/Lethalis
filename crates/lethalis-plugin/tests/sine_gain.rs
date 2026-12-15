// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The CLAP callback drives the sine and round-trips the gain.
//!
//! Written before that wiring. Note 69 with the gain stepping from 0 to 1
//! at sample 64 is silent before the step and sounding after it. Saving,
//! forcing the gain to 0, and loading brings the tone back. The only
//! parameter is id 0, `Gain`, `0..=1`, default `0.8`.

use clack_extensions::params::{ParamInfoBuffer, PluginParams};
use clack_extensions::state::PluginState;
use clack_host::events::event_types::{NoteOnEvent, ParamValueEvent};
use clack_host::events::io::{EventBuffer, InputEvents, OutputEvents};
use clack_host::prelude::*;
use clack_host::process::audio_buffers::{
    AudioPortBuffer, AudioPortBufferType, AudioPorts, InputAudioBuffers,
};
use clack_plugin::prelude::SinglePluginEntry;
use lethalis_patch::Patch;
use lethalis_plugin::LethalisPlugin;

const FRAMES: usize = 128;
const STEP: usize = 64;
const RATE: f64 = 48_000.0;
/// Below this, the post-step sine is still the attack from silence.
const SOUNDING: f32 = 0.05;

#[cfg(debug_assertions)]
#[global_allocator]
static TEST_ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[test]
fn gain_is_the_only_parameter_and_defaults_to_eight_tenths() {
    let entry = load_entry();
    let host = host_info();
    let mut instance =
        PluginInstance::<()>::new(|()| (), |()| (), &entry, c"com.nerpson.lethalis", &host)
            .expect("instantiate");
    let handle = instance.plugin_handle();
    let params = handle
        .get_extension::<PluginParams>()
        .expect("params extension");
    assert_eq!(params.count(&handle), 1);
    let mut buffer = ParamInfoBuffer::new();
    let info = params
        .get_info(&handle, 0, &mut buffer)
        .expect("parameter 0");
    assert_eq!(info.id, ClapId::new(0));
    assert_eq!(trimmed(info.name), b"Gain");
    assert_eq!(info.min_value, 0.0);
    assert_eq!(info.max_value, 1.0);
    assert_eq!(info.default_value, 0.8);
    assert_eq!(params.get_value(&handle, ClapId::new(0)), Some(0.8));
    for id in [1_u32, 16, 0x0001_0000, 0x0001_0000 + 511] {
        assert_eq!(
            params.get_value(&handle, ClapId::new(id)),
            None,
            "parameter id {id} is not part of the skeleton"
        );
    }
}

#[test]
fn note_69_steps_the_gain_at_sample_64_and_the_state_round_trips() {
    let entry = load_entry();
    let host = host_info();
    let mut instance =
        PluginInstance::<()>::new(|()| (), |()| (), &entry, c"com.nerpson.lethalis", &host)
            .expect("instantiate");
    let activated = instance
        .activate(
            |(), _main| (),
            PluginAudioConfiguration {
                sample_rate: RATE,
                min_frames_count: 1,
                max_frames_count: u32::try_from(FRAMES).expect("frames"),
            },
        )
        .expect("activate");
    let mut processor = activated.start_processing().expect("start");

    let mut stepped = EventBuffer::with_capacity(4);
    stepped.push(&ParamValueEvent::new(
        0,
        ClapId::new(0),
        Pckn::match_all(),
        0.0,
    ));
    stepped.push(&NoteOnEvent::new(
        0,
        Pckn::new(0_u16, 0_u16, 69_u16, 1_u32),
        1.0,
    ));
    stepped.push(&ParamValueEvent::new(
        u32::try_from(STEP).expect("step"),
        ClapId::new(0),
        Pckn::match_all(),
        1.0,
    ));
    let left = render(&mut processor, &stepped);
    assert!(
        left[..STEP].iter().all(|sample| *sample == 0.0),
        "samples before the gain step must be silent"
    );
    assert!(
        left[STEP..].iter().any(|sample| sample.abs() > SOUNDING),
        "samples after the gain step must sound"
    );

    let saved = save_state(&mut instance);
    let patch = Patch::from_bytes(&saved).expect("schema v0");
    assert_eq!(patch.gain().to_bits(), 1.0_f32.to_bits());

    let mut forced = EventBuffer::with_capacity(1);
    forced.push(&ParamValueEvent::new(
        0,
        ClapId::new(0),
        Pckn::match_all(),
        0.0,
    ));
    let silent = render(&mut processor, &forced);
    assert!(
        silent.iter().all(|sample| *sample == 0.0),
        "forcing the gain to 0 silences the held note"
    );

    load_state(&mut instance, &saved);
    let restored = render(&mut processor, &EventBuffer::new());
    assert!(
        restored.iter().any(|sample| sample.abs() > SOUNDING),
        "loading the saved gain brings the tone back"
    );

    let finished = processor.stop_processing();
    instance.deactivate(finished);
}

fn load_entry() -> PluginEntry {
    PluginEntry::load_from_clack::<SinglePluginEntry<LethalisPlugin>>(c"Lethalis.clap")
        .expect("entry")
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

fn trimmed(name: &[u8]) -> &[u8] {
    name.iter()
        .position(|byte| *byte == 0)
        .map_or(name, |end| &name[..end])
}

fn save_state(instance: &mut PluginInstance<()>) -> Vec<u8> {
    let handle = instance.plugin_handle();
    let state = handle.get_extension::<PluginState>().expect("state");
    let mut blob = Vec::new();
    state.save(&handle, &mut blob).expect("save");
    blob
}

fn load_state(instance: &mut PluginInstance<()>, bytes: &[u8]) {
    let handle = instance.plugin_handle();
    let state = handle.get_extension::<PluginState>().expect("state");
    state.load(&handle, &mut &bytes[..]).expect("load");
}

fn render(processor: &mut StartedPluginAudioProcessor<()>, events: &EventBuffer) -> Vec<f32> {
    let mut left = vec![0.25_f32; FRAMES];
    let mut right = vec![0.25_f32; FRAMES];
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
            processor
                .process(
                    &inputs,
                    &mut outputs,
                    &input_events,
                    &mut output_events,
                    Some(0),
                    None,
                )
                .expect("process");
        });
        left
    };
    assert!(
        right
            .iter()
            .zip(rendered.iter())
            .all(|(got, want)| got.to_bits() == want.to_bits()),
        "the right channel is the same sine"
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
