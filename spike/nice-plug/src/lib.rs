// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Sine spike on nice-plug 0.4.2.
//!
//! One gain parameter, a polyphonic sine, a persisted slot label, and an
//! empty baseview editor. CLAP id `com.nerpson.lethalis.spike.nice-plug` is
//! throwaway: ADR-0003 freezes the real ids.

mod editor;

use editor::EmptyEditor;
use nice_plug::prelude::*;
use parking_lot::Mutex;
use std::sync::Arc;

const MAX_VOICES: usize = 8;

pub struct Sine {
    params: Arc<SineParams>,
    sample_rate: f32,
    voices: [Voice; MAX_VOICES],
}

#[derive(Params)]
pub struct SineParams {
    #[id = "gain"]
    pub gain: FloatParam,

    /// Non-parameter state. The host-slot binding name will live in the
    /// patch, not in the parameter list; this field only proves the
    /// framework round-trips a string beside the parameter.
    #[persist = "slot_label"]
    pub slot_label: Mutex<String>,
}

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

impl Default for Sine {
    fn default() -> Self {
        Self {
            params: Arc::new(SineParams::default()),
            sample_rate: 48_000.0,
            voices: [Voice::idle(); MAX_VOICES],
        }
    }
}

impl Default for SineParams {
    fn default() -> Self {
        Self {
            gain: FloatParam::new(
                "Gain",
                0.25,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::None)
            .with_step_size(0.001),
            slot_label: Mutex::new("—".to_string()),
        }
    }
}

impl Sine {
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

    fn set_tuning(&mut self, key: u8, tuning: f32) {
        for voice in &mut self.voices {
            if voice.active && voice.key == key {
                voice.tuning = tuning;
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

impl Plugin for Sine {
    const NAME: &'static str = "Lethalis Spike Nice Plug";
    const VENDOR: &'static str = "Nerpson";
    const URL: &'static str = "https://gitlab.com/Nerpson/lethalis";
    const EMAIL: &'static str = "nicolas.jullien.nj@gmail.com";
    const VERSION: &'static str = "0.0.0";

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;
    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = EmptyEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        Some(EmptyEditor::new())
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        true
    }

    fn reset(&mut self) {
        self.voices = [Voice::idle(); MAX_VOICES];
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut next_event = context.next_event();
        let mut alive = false;
        for (sample_id, channel_samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > sample_id as u32 {
                    break;
                }
                match event {
                    NoteEvent::NoteOn { key, velocity, .. } => {
                        self.note_on(key.number_or_middle_c(), velocity);
                    }
                    NoteEvent::NoteOff { key, .. } => {
                        if let Some(number) = key.number() {
                            self.note_off(number);
                        }
                    }
                    NoteEvent::PolyTuning { key, tuning, .. } => {
                        if let Some(number) = key.number() {
                            self.set_tuning(number, tuning);
                        }
                    }
                    NoteEvent::PolyPressure { key, pressure, .. } => {
                        if let Some(number) = key.number() {
                            for voice in &mut self.voices {
                                if voice.active && voice.key == number {
                                    voice.velocity = pressure;
                                }
                            }
                        }
                    }
                    _ => {}
                }
                next_event = context.next_event();
            }

            let gain = self.params.gain.smoothed.next();
            let sample = self.render(gain);
            for channel in channel_samples {
                *channel = sample;
            }
            alive |= self.voices.iter().any(|voice| voice.active);
        }

        if alive {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }
}

impl ClapPlugin for Sine {
    const CLAP_ID: &'static str = "com.nerpson.lethalis.spike.nice-plug";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Throwaway sine spike");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(Self::URL);
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::Instrument,
        ClapFeature::Synthesizer,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for Sine {
    const VST3_CLASS_ID: [u8; 16] = *b"LethalisSpikeNP!";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Instrument, Vst3SubCategory::Synth];
}

nice_export_clap!(Sine);
nice_export_vst3!(Sine);
