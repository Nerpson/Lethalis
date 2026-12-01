// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Sine spike on truce 7.0.2.
//!
//! Identity comes from `truce.toml` (`com.nerpson.lethalis.spike.truce`) and
//! is throwaway. The editor is an empty built-in grid, which is a baseview
//! window with no controls.

use std::sync::{Arc, RwLock};

use truce::prelude::*;
use truce_core::midi::per_note_bend_semitones;
use truce_gui::IntoLayoutEditor;
use truce_gui_types::layout::{GridLayout, widgets};

const MAX_VOICES: usize = 8;

#[derive(State, Clone)]
pub struct SlotMemo {
    pub text: String,
}

impl Default for SlotMemo {
    fn default() -> Self {
        Self {
            text: "—".to_string(),
        }
    }
}

#[derive(Params)]
pub struct SineParams {
    #[param(name = "Gain", range = "linear(0, 1)", default = 0.25)]
    pub gain: FloatParam,

    #[persist = "slot_label"]
    pub slot_label: RwLock<SlotMemo>,
}

pub struct Sine;

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    key: u8,
    tuning: f32,
    velocity: f32,
    phase: f32,
}

impl Voice {
    const fn idle() -> Self {
        Self {
            active: false,
            key: 0,
            tuning: 0.0,
            velocity: 0.0,
            phase: 0.0,
        }
    }
}

pub struct SineDsp {
    sample_rate: f32,
    voices: [Voice; MAX_VOICES],
}

impl Default for SineDsp {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            voices: [Voice::idle(); MAX_VOICES],
        }
    }
}

impl SineDsp {
    fn note_on(&mut self, key: u8, velocity: f32) {
        let index = self
            .voices
            .iter()
            .position(|voice| !voice.active)
            .unwrap_or(0);
        self.voices[index] = Voice {
            active: true,
            key,
            tuning: 0.0,
            velocity,
            phase: 0.0,
        };
    }

    fn note_off(&mut self, key: u8) {
        for voice in &mut self.voices {
            if voice.active && voice.key == key {
                voice.active = false;
            }
        }
    }

    fn render(&mut self, gain: f32) -> f32 {
        let mut sample = 0.0;
        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let freq = 440.0 * 2.0_f32.powf((f32::from(voice.key) - 69.0 + voice.tuning) / 12.0);
            voice.phase += freq / self.sample_rate;
            if voice.phase >= 1.0 {
                voice.phase -= 1.0;
            }
            sample += (voice.phase * std::f32::consts::TAU).sin() * voice.velocity;
        }
        sample * gain
    }
}

impl PluginLogic for Sine {
    type Params = SineParams;
    type DspState = SineDsp;

    fn bus_layouts() -> Vec<BusLayout> {
        BusLayout::stereo_and_mono_output()
    }

    fn reset(state: &mut SineDsp, _params: &SineParams, config: &AudioConfig) {
        *state = SineDsp::default();
        state.sample_rate = config.sample_rate as f32;
    }

    fn process(
        state: &mut SineDsp,
        params: &SineParams,
        buffer: &mut AudioBuffer,
        events: &EventList,
        _context: &mut ProcessContext,
    ) -> ProcessStatus {
        let mut next = 0;
        let channels = buffer.num_output_channels();
        for i in 0..buffer.num_samples() {
            while let Some(event) = events.get(next) {
                if event.sample_offset as usize > i {
                    break;
                }
                match &event.body {
                    EventBody::NoteOn { note, velocity, .. } => {
                        state.note_on(*note, f32::from(*velocity) / 127.0);
                    }
                    EventBody::NoteOn2 { note, velocity, .. } => {
                        state.note_on(*note, f32::from(*velocity) / 65535.0);
                    }
                    EventBody::NoteOff { note, .. } | EventBody::NoteOff2 { note, .. } => {
                        state.note_off(*note);
                    }
                    EventBody::PerNotePitchBend { note, value, .. } => {
                        let tuning = per_note_bend_semitones(*value) as f32;
                        for voice in &mut state.voices {
                            if voice.active && voice.key == *note {
                                voice.tuning = tuning;
                            }
                        }
                    }
                    EventBody::PitchBend { value, .. } => {
                        // MIDI 1 down-conversion of a note expression, if midi2 is off.
                        let semis = (f32::from(*value) - 8192.0) / 8192.0 * 48.0;
                        for voice in &mut state.voices {
                            if voice.active {
                                voice.tuning = semis;
                            }
                        }
                    }
                    _ => {}
                }
                next += 1;
            }

            let sample = state.render(params.gain.read());
            if channels > 0 {
                buffer.output(0)[i] = sample;
            }
            if channels > 1 {
                buffer.output(1)[i] = sample;
            }
        }

        if state.voices.iter().any(|voice| voice.active) {
            ProcessStatus::Normal
        } else {
            ProcessStatus::Tail(0)
        }
    }

    fn editor(params: Arc<SineParams>) -> Box<dyn Editor> {
        GridLayout::build(vec![widgets(vec![])])
            .with_title("Lethalis")
            .into_editor(&params)
    }
}

truce::plugin! {
    logic: Sine,
    params: SineParams,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_label_persists() {
        let params = SineParams::new();
        let blob = params.serialize_persist();
        assert!(!blob.is_empty(), "persist blob should carry the slot label");
        params.slot_label.write().unwrap().text = "Osc 1 · Wavetable Pos".to_string();
        let saved = params.serialize_persist();
        let fresh = SineParams::new();
        fresh.load_persist(&saved);
        assert_eq!(fresh.slot_label.read().unwrap().text, "Osc 1 · Wavetable Pos");
    }
}
