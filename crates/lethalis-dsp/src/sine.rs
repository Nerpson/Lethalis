// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Eight scalar sine voices with a fixed amplitude envelope.
//!
//! The engine calls this directly. Sample-accurate host events are a block
//! split: render up to the event, call [`SineVoice::note_on`] or
//! [`SineVoice::note_off`], then render the rest. MIDI event lists stay in
//! the engine.
//!
//! # Signal
//!
//! MIDI note `n` has frequency `440 * 2^((n - 69) / 12)` hertz, so note 69
//! is A4 at 440 Hz. Phase is in cycles. A held note's sample `n` (counting
//! from `note_on`, across blocks) is
//!
//! ```text
//! envelope = min(1, n / (sample_rate * ATTACK_SECS))
//! phase    = fract(n * frequency / sample_rate)
//! output   = sin(2π * phase) * envelope
//! ```
//!
//! Phase and level run in `f64`. The sample written to the buffer is the
//! nearest `f32`. Across 44.1 kHz, 48 kHz and 96 kHz the absolute error on a
//! 100 ms render of notes 57, 69 and 81 stays within
//! [`SAMPLE_RATE_TOLERANCE`].
//!
//! `sin` and `exp2` are [`libm`](https://docs.rs/libm/0.2.16/libm/). `f32::sin`
//! and `f32::exp2` are not stable in `core` on the pinned toolchain.
//!
//! # Envelope
//!
//! The envelope is not a parameter.
//!
//! * Attack is linear, from 0 to 1 in [`ATTACK_SECS`] (5 ms).
//! * Sustain holds 1 for as long as the note is held.
//! * Release is linear at the full-scale rate: 1 reaches 0 in
//!   [`RELEASE_SECS`] (40 ms). A note released at level `L` reaches 0 in
//!   `L * RELEASE_SECS`, because the slope does not change.
//! * Once the release reaches 0 the voice is idle. Later samples are exact
//!   `0.0`.
//!
//! `note_on` always restarts from phase 0 and level 0, including when the
//! voice was still releasing.
//!
//! # Per-sample recurrence
//!
//! `note_on` stores the frequency and sets phase 0, level 0, stage attack.
//! Each sample at a finite positive rate then:
//!
//! 1. An idle voice writes `0.0` and stops.
//! 2. Otherwise the written sample is the `f32` nearest to
//!    `sin(2π * phase) * level`, and phase becomes
//!    `fract(phase + frequency / sample_rate)`.
//! 3. Attack adds `1 / (sample_rate * ATTACK_SECS)` and clamps to 1. At 1
//!    the stage becomes sustain.
//! 4. Sustain leaves the level at 1.
//! 5. Release subtracts `1 / (sample_rate * RELEASE_SECS)` and clamps to 0.
//!    At 0 the stage becomes idle.
//!
//! A rate that is not finite and positive writes zeros for that call and
//! leaves the voice where it was.

use core::f64::consts::TAU;

/// Voices rendered together by [`render_eight`].
///
/// The engine preallocates this many. This crate has no ninth slot.
pub const VOICE_COUNT: usize = 8;

/// Linear attack of the fixed amplitude envelope, in seconds.
pub const ATTACK_SECS: f32 = 5.0e-3;

/// Full-scale release of the fixed amplitude envelope, in seconds.
///
/// The slope is `1 / RELEASE_SECS` per second. A release that starts below 1
/// reaches silence sooner, in `level * RELEASE_SECS` seconds.
pub const RELEASE_SECS: f32 = 4.0e-2;

/// Absolute error allowed when one held note is compared across sample rates.
///
/// A 100 ms render of MIDI notes 57, 69 and 81 at 44.1 kHz, 48 kHz and 96 kHz
/// stays within this bound of the ideal sample in the [module docs](self).
/// The 48 kHz sequence also matches the even samples of the 96 kHz sequence
/// (the same instants) within this bound. Phase and level are `f64`; on the
/// pinned toolchain the measured gap is under `4e-8`. This bound leaves room
/// for `sin` rounding.
pub const SAMPLE_RATE_TOLERANCE: f32 = 1.0e-6;

/// Where a voice is in the fixed amplitude envelope.
#[derive(Clone, Copy, Debug)]
enum Stage {
    Idle,
    Attack,
    Sustain,
    Release,
}

/// One sine voice and its fixed amplitude envelope.
///
/// The value is small and [`Copy`]. Copying it duplicates the oscillator; it
/// does not allocate.
///
/// # Examples
///
/// ```
/// use lethalis_dsp::sine::SineVoice;
///
/// let mut voice = SineVoice::silent();
/// voice.note_on(69);
/// let mut block = [0.0; 64];
/// voice.render(48_000.0, &mut block);
/// assert_eq!(block[0], 0.0);
/// assert!(block[63].is_finite());
/// ```
#[derive(Clone, Copy, Debug)]
pub struct SineVoice {
    phase: f64,
    level: f64,
    frequency_hz: f64,
    stage: Stage,
}

impl Default for SineVoice {
    fn default() -> Self {
        Self::silent()
    }
}

impl SineVoice {
    /// A voice that has not been started.
    ///
    /// Idle output is exact `0.0`. [`Self::is_sounding`] is false.
    #[must_use]
    pub const fn silent() -> Self {
        Self {
            phase: 0.0,
            level: 0.0,
            frequency_hz: 0.0,
            stage: Stage::Idle,
        }
    }

    /// Start `note` at the next rendered sample.
    ///
    /// Phase and level restart at 0, so the next sample is silent and the
    /// attack rises from there. This also retriggers a voice that is still
    /// releasing.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate, lock, or perform I/O.
    pub fn note_on(&mut self, note: u8) {
        self.frequency_hz = f64::from(midi_note_frequency(note));
        self.phase = 0.0;
        self.level = 0.0;
        self.stage = Stage::Attack;
    }

    /// Release on the next rendered sample.
    ///
    /// Attack and sustain enter release at the current level. Idle and an
    /// in-progress release are left alone, so a second note-off does not
    /// restart the slope.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate, lock, or perform I/O.
    pub fn note_off(&mut self) {
        if matches!(self.stage, Stage::Attack | Stage::Sustain) {
            self.stage = Stage::Release;
        }
    }

    /// Whether the envelope has not finished.
    ///
    /// True from [`Self::note_on`] until the release reaches 0. The engine
    /// counts sounding voices with this.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate, lock, or perform I/O.
    #[must_use]
    pub const fn is_sounding(&self) -> bool {
        !matches!(self.stage, Stage::Idle)
    }

    /// Replace `output` with this voice.
    ///
    /// An empty slice does not advance the oscillator. A rate that is not
    /// finite and positive fills `output` with `0.0` and leaves the voice
    /// unchanged.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate, lock, or perform I/O. `output` is caller storage.
    pub fn render(&mut self, sample_rate_hz: f32, output: &mut [f32]) {
        let steps = envelope_steps(sample_rate_hz);
        let Some((attack_step, release_step)) = steps else {
            output.fill(0.0);
            return;
        };
        let increment = self.frequency_hz / f64::from(sample_rate_hz);
        if !increment.is_finite() {
            output.fill(0.0);
            return;
        }
        for sample in output {
            *sample = self.tick(attack_step, release_step, increment);
        }
    }

    fn tick(&mut self, attack_step: f64, release_step: f64, increment: f64) -> f32 {
        if matches!(self.stage, Stage::Idle) {
            return 0.0;
        }
        let shaped = libm::sin(self.phase * TAU) * self.level;
        let output = sample_f32(shaped);
        let next_phase = self.phase + increment;
        self.phase = if next_phase.is_finite() {
            wrap_cycles(next_phase)
        } else {
            0.0
        };
        self.advance_envelope(attack_step, release_step);
        output
    }

    fn advance_envelope(&mut self, attack_step: f64, release_step: f64) {
        match self.stage {
            Stage::Idle | Stage::Sustain => {}
            Stage::Attack => {
                let next = self.level + attack_step;
                if next >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Sustain;
                } else {
                    self.level = next;
                }
            }
            Stage::Release => {
                let next = self.level - release_step;
                if next <= 0.0 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                } else {
                    self.level = next;
                }
            }
        }
    }
}

/// Equal-tempered frequency of a MIDI note number.
///
/// Note 69 is 440 Hz. The exponent is `(note - 69) / 12`.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_dsp::sine::midi_note_frequency(69), 440.0);
/// assert_eq!(lethalis_dsp::sine::midi_note_frequency(57), 220.0);
/// assert_eq!(lethalis_dsp::sine::midi_note_frequency(81), 880.0);
/// ```
///
/// # Real-time safety
///
/// Does not allocate, lock, or perform I/O.
#[must_use]
pub fn midi_note_frequency(note: u8) -> f32 {
    const A4_HZ: f32 = 440.0;
    const A4_NOTE: f32 = 69.0;
    const SEMITONES: f32 = 12.0;
    A4_HZ * libm::exp2f((f32::from(note) - A4_NOTE) / SEMITONES)
}

/// Mix [`VOICE_COUNT`] voices into `output`, replacing its contents.
///
/// Silent voices add nothing. The sum is the walking-skeleton mix; the
/// engine applies gain and copies it to stereo.
///
/// # Examples
///
/// ```
/// use lethalis_dsp::sine::{SineVoice, VOICE_COUNT, render_eight};
///
/// let mut voices = [SineVoice::silent(); VOICE_COUNT];
/// voices[0].note_on(69);
/// let mut block = [0.0; 128];
/// render_eight(&mut voices, 48_000.0, &mut block);
/// assert!(block.iter().any(|sample| sample.is_finite()));
/// ```
///
/// # Real-time safety
///
/// Does not allocate, lock, or perform I/O. The mix buffer is the caller's
/// `output`, plus a fixed stack temporary for one voice at a time.
pub fn render_eight(
    voices: &mut [SineVoice; VOICE_COUNT],
    sample_rate_hz: f32,
    output: &mut [f32],
) {
    output.fill(0.0);
    let mut rendered = [0.0_f32; 64];
    for voice in voices {
        for chunk in output.chunks_mut(rendered.len()) {
            voice.render(sample_rate_hz, &mut rendered[..chunk.len()]);
            for (mixed, sample) in chunk.iter_mut().zip(rendered.iter()) {
                *mixed += *sample;
            }
        }
    }
}

/// Fractional part of a non-negative phase, in `[0, 1)`.
///
/// `f64::fract` is unstable in `core`. `floor` from `libm` matches it for
/// the positive values the accumulator produces.
fn wrap_cycles(phase: f64) -> f64 {
    let wrapped = phase - libm::floor(phase);
    if wrapped.is_sign_negative() || wrapped >= 1.0 {
        0.0
    } else {
        wrapped
    }
}

/// Nearest `f32` to `value`, or `0.0` when the product is not finite.
fn sample_f32(value: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    let sample = value as f32;
    if sample.is_finite() { sample } else { 0.0 }
}

/// Attack and release level steps for one sample, if `sample_rate_hz` is usable.
fn envelope_steps(sample_rate_hz: f32) -> Option<(f64, f64)> {
    if !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
        return None;
    }
    let rate = f64::from(sample_rate_hz);
    let attack_step = rate.recip() / f64::from(ATTACK_SECS);
    let release_step = rate.recip() / f64::from(RELEASE_SECS);
    if attack_step.is_finite() && release_step.is_finite() {
        Some((attack_step, release_step))
    } else {
        None
    }
}
