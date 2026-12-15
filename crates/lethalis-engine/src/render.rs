// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Stereo mix of the eight scalar sine voices.
//!
//! [`SineRenderer::process`] is the audio callback for the walking skeleton.
//! It reads the host's notes and gain, splits the block at each event
//! offset, and mixes [`lethalis_dsp::sine::render_eight`] into interleaved
//! stereo. The gain base is stored in an [`atomic_float::AtomicF32`]. The
//! voice-count snapshot is a [`triple_buffer`] publish.
//!
//! A new note takes the lowest silent slot. A voice whose envelope has not
//! finished is left alone: [`lethalis_dsp::sine::SineVoice::note_on`] would
//! restart it from level 0. When every slot is still sounding, a further
//! note-on is ignored. Velocity is not applied; the envelope in
//! `lethalis-dsp` is fixed, and gain is the only level control.
//!
//! Events are not sorted. Notes at one offset run in delivery order, then
//! gain changes at that same offset run in their own delivery order. An
//! offset outside `0..frames` is discarded when the block is consumed.
//! Sample-accurate gain changes scale the rest of the block and are not
//! written back to the atomic base. [`SineRenderer::save`] serialises the
//! host's gain base, so one of those changes is not the blob.
//! [`SineRenderer::load`] parses schema v0 off the audio thread and writes
//! the gain back to that base. [`SineRenderer::process`] does not parse.
//!
//! `output` is interleaved stereo. Frame `n` is `output[2n]` and
//! `output[2n + 1]`, and both samples are the mono mix times the gain.
//! A trailing odd sample is left untouched. A gain of zero writes exact
//! `0.0` and still advances the voices.

use std::sync::atomic::Ordering;

use atomic_float::AtomicF32;
use lethalis_dsp::sine::{SineVoice, VOICE_COUNT, render_eight};
use lethalis_host::{Gain, Host, NoteEvent, NoteNumber, VoiceCount};
use lethalis_patch::{Patch, SchemaError};
use triple_buffer::{Input, Output};

use crate::denormals::DenormalScope;

/// Mono samples rendered in one stack buffer.
const CHUNK: usize = 64;

/// Eight preallocated sine voices, the gain base, and the voice-count producer.
///
/// Construct it with [`SineRenderer::new`] before the audio thread starts.
/// [`process`](SineRenderer::process) is the callback.
///
/// # Examples
///
/// ```
/// use lethalis_engine::{SineRenderer, VoiceCountSnapshot};
/// use lethalis_host::{
///     Gain, Host, HostDouble, NoteNumber, NoteOn, SampleOffset, Velocity, VoiceCount,
/// };
///
/// let (mut renderer, mut voices) = SineRenderer::new();
/// let mut host = HostDouble::new();
/// host.set_gain(Gain::UNITY);
/// host.note_on(NoteOn::new(
///     SampleOffset::new(0),
///     NoteNumber::new(69).expect("A4"),
///     Velocity::MAX,
/// ));
/// let mut block = [0.0; 64];
/// renderer.process(&mut host, 48_000.0, &mut block);
/// assert_eq!(voices.latest(), VoiceCount::new(1));
/// assert_eq!(renderer.gain_base(), Gain::UNITY);
/// ```
#[must_use = "the renderer is discarded"]
pub struct SineRenderer {
    voices: [SineVoice; VOICE_COUNT],
    /// Note held by each slot, cleared on note-off while the release still runs.
    held: [Option<NoteNumber>; VOICE_COUNT],
    gain: AtomicF32,
    voice_count: Input<VoiceCount>,
}

/// Latest voice-count snapshot published by [`SineRenderer::process`].
///
/// The audio thread writes it. This end is the one the editor reads.
#[must_use = "the voice-count snapshot is discarded"]
pub struct VoiceCountSnapshot {
    voice_count: Output<VoiceCount>,
}

impl SineRenderer {
    /// Eight silent voices, a silent gain base, and a zero voice count.
    ///
    /// The snapshot starts at [`VoiceCount::NONE`] until the first
    /// [`process`](Self::process).
    ///
    /// # Real-time safety
    ///
    /// Allocates the triple buffer. Not an audio-thread method.
    pub fn new() -> (Self, VoiceCountSnapshot) {
        let (input, output) = triple_buffer::triple_buffer(&VoiceCount::NONE);
        let renderer = Self {
            voices: [SineVoice::silent(); VOICE_COUNT],
            held: [None; VOICE_COUNT],
            gain: AtomicF32::new(Gain::SILENT.get()),
            voice_count: input,
        };
        (
            renderer,
            VoiceCountSnapshot {
                voice_count: output,
            },
        )
    }

    /// Gain base last stored for the audio thread.
    ///
    /// [`process`](Self::process) writes the host's gain base into the atomic
    /// and then loads it. A value that is not a [`Gain`] reads back as
    /// [`Gain::SILENT`].
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic load. Does not allocate or lock.
    pub fn gain_base(&self) -> Gain {
        Gain::new(self.gain.load(Ordering::Relaxed)).unwrap_or(Gain::SILENT)
    }

    /// Schema v0 bytes for the host's gain base.
    ///
    /// The value is [`Host::gain`], not a sample-accurate change and not the
    /// atomic. [`process`](Self::process) copies that base into the atomic
    /// at the start of a block and does not write a sample-accurate change
    /// back, so after `process` the atomic and this blob agree. A `set_gain`
    /// that has not been through `process` is still what this returns: that
    /// is the gain the next block will use. This method does not store into
    /// the atomic.
    ///
    /// # Real-time safety
    ///
    /// Allocates the byte buffer. Not an audio-thread method.
    ///
    /// # Panics
    ///
    /// Panics if the host gain is outside `0..=1`. [`Gain`] rejects those
    /// values, so that panic is a bug in the host.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_engine::SineRenderer;
    /// use lethalis_host::{Gain, Host, HostDouble};
    /// use lethalis_patch::Patch;
    ///
    /// let (renderer, _voices) = SineRenderer::new();
    /// let mut host = HostDouble::new();
    /// host.set_gain(Gain::new(0.25).expect("in range"));
    /// let bytes = renderer.save(&host);
    /// assert_eq!(Patch::from_bytes(&bytes).expect("schema v0").gain(), 0.25);
    /// ```
    #[must_use]
    pub fn save(&self, host: &impl Host) -> Vec<u8> {
        let patch = Patch::try_new(host.gain().get()).expect("a host gain is inside 0..=1");
        patch.to_bytes()
    }

    /// Replace the gain base with a schema v0 blob.
    ///
    /// On success the host base and the atomic both become the parsed gain,
    /// so the next [`process`](Self::process) and [`gain_base`](Self::gain_base)
    /// agree. Voices are left as they are. The host's opaque state blob is
    /// not replaced; the caller keeps the bytes.
    ///
    /// On error neither the host base nor the atomic changes.
    ///
    /// # Real-time safety
    ///
    /// Parses and may allocate. Not an audio-thread method. `process` does
    /// not call this.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_engine::SineRenderer;
    /// use lethalis_host::{Gain, Host, HostDouble};
    /// use lethalis_patch::SchemaError;
    ///
    /// let (renderer, _voices) = SineRenderer::new();
    /// let mut host = HostDouble::new();
    /// host.set_gain(Gain::UNITY);
    /// let bytes = renderer.save(&host);
    /// host.set_gain(Gain::SILENT);
    /// renderer.load(&mut host, &bytes).expect("schema v0");
    /// assert_eq!(host.gain(), Gain::UNITY);
    /// assert_eq!(
    ///     renderer.load(&mut host, br#"{"schema":1,"gain":0.2}"#),
    ///     Err(SchemaError::UnknownVersion(1))
    /// );
    /// assert_eq!(host.gain(), Gain::UNITY);
    /// ```
    pub fn load(&self, host: &mut impl Host, bytes: &[u8]) -> Result<(), SchemaError> {
        let patch = Patch::from_bytes(bytes)?;
        let gain = Gain::new(patch.gain()).expect("schema v0 gain is inside 0..=1");
        host.set_gain(gain);
        self.gain.store(gain.get(), Ordering::Relaxed);
        Ok(())
    }

    /// Store `gain` as the atomic base.
    ///
    /// [`process`](Self::process) copies [`Host::gain`] into the atomic at
    /// the start of a block and does not write a sample-accurate change
    /// back. The CLAP shell calls this after it has stored that same value
    /// with [`Host::set_gain`], so the atomic and the host base agree with
    /// the gain the block ended on. [`save`](Self::save) then serialises
    /// the host base.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic store. Does not allocate or lock, and does not
    /// call the host.
    pub fn set_gain_base(&self, gain: Gain) {
        self.gain.store(gain.get(), Ordering::Relaxed);
    }

    /// Render one block from `host` into interleaved stereo `output`.
    ///
    /// The host's gain base is stored in the [`atomic_float::AtomicF32`] and
    /// loaded back for the start of the block. The host's state bytes are
    /// not read and are not parsed. Note-ons and note-offs take
    /// effect at their sample offset. The voice-count snapshot published
    /// afterwards is how many envelopes have not finished. The host's notes
    /// and gain changes for this block are then cleared.
    ///
    /// On `x86_64`, flush-to-zero and denormals-are-zero are set for the call
    /// and restored afterwards. On other targets the same scope runs and
    /// changes no register.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate or lock. `output` and the eight voices already
    /// exist. The triple-buffer publish and the atomic store do not allocate.
    pub fn process(&mut self, host: &mut impl Host, sample_rate_hz: f32, output: &mut [f32]) {
        let _scope = DenormalScope::enter();
        self.gain.store(host.gain().get(), Ordering::Relaxed);
        let mut gain = self.gain.load(Ordering::Relaxed);
        let frames = output.len() / 2;
        let mut cursor = 0_usize;
        while cursor < frames {
            let at = u32::try_from(cursor).unwrap_or(u32::MAX);
            self.apply_events(host, at, &mut gain);
            let end = next_boundary(host, at, frames);
            self.mix_span(sample_rate_hz, gain, output, cursor, end);
            cursor = end;
        }
        let sounding = self
            .voices
            .iter()
            .filter(|voice| voice.is_sounding())
            .count();
        let sounding = u32::try_from(sounding).unwrap_or(u32::MAX);
        self.voice_count.write(VoiceCount::new(sounding));
        host.clear_block();
    }

    fn apply_events(&mut self, host: &impl Host, at: u32, gain: &mut f32) {
        for event in host.notes() {
            if event.offset().samples() != at {
                continue;
            }
            match event {
                NoteEvent::On(note_on) => self.start_note(note_on.note()),
                NoteEvent::Off(note_off) => self.stop_note(note_off.note()),
            }
        }
        for change in host.gain_changes() {
            if change.offset().samples() == at {
                *gain = change.gain().get();
            }
        }
    }

    fn start_note(&mut self, note: NoteNumber) {
        for index in 0..VOICE_COUNT {
            if self.voices[index].is_sounding() {
                continue;
            }
            self.voices[index].note_on(note.get());
            self.held[index] = Some(note);
            return;
        }
    }

    fn stop_note(&mut self, note: NoteNumber) {
        for index in 0..VOICE_COUNT {
            if self.held[index] == Some(note) && self.voices[index].is_sounding() {
                self.voices[index].note_off();
                self.held[index] = None;
                return;
            }
        }
    }

    fn mix_span(
        &mut self,
        sample_rate_hz: f32,
        gain: f32,
        output: &mut [f32],
        start: usize,
        end: usize,
    ) {
        let silent = gain <= 0.0;
        let mut mono = [0.0_f32; CHUNK];
        let mut cursor = start;
        while cursor < end {
            let count = (end - cursor).min(CHUNK);
            render_eight(&mut self.voices, sample_rate_hz, &mut mono[..count]);
            for (step, mixed) in mono[..count].iter().enumerate() {
                let sample = if silent { 0.0 } else { *mixed * gain };
                let frame = cursor + step;
                output[frame * 2] = sample;
                output[frame * 2 + 1] = sample;
            }
            cursor += count;
        }
    }
}

impl VoiceCountSnapshot {
    /// Latest published count.
    ///
    /// [`VoiceCount::NONE`] until the first [`SineRenderer::process`] publishes.
    ///
    /// # Real-time safety
    ///
    /// Copies one integer out of the triple buffer. Does not allocate or lock.
    pub fn latest(&mut self) -> VoiceCount {
        *self.voice_count.read()
    }
}

fn next_boundary(host: &impl Host, after: u32, frames: usize) -> usize {
    let mut next = frames;
    let after_frames = usize::try_from(after).unwrap_or(usize::MAX);
    for event in host.notes() {
        consider_offset(event.offset().samples(), after_frames, &mut next);
    }
    for change in host.gain_changes() {
        consider_offset(change.offset().samples(), after_frames, &mut next);
    }
    next
}

fn consider_offset(offset: u32, after: usize, next: &mut usize) {
    let Some(offset) = usize::try_from(offset).ok() else {
        return;
    };
    if offset > after && offset < *next {
        *next = offset;
    }
}

#[cfg(test)]
mod tests {
    use lethalis_dsp::sine::SineVoice;
    use lethalis_host::{
        Gain, GainChange, Host, HostDouble, NoteNumber, NoteOff, NoteOn, SampleOffset, Velocity,
    };
    use lethalis_patch::Patch;

    use super::{SineRenderer, VoiceCountSnapshot};

    const RATE: f32 = 48_000.0;

    fn note_on(offset: u32, note: u8) -> NoteOn {
        NoteOn::new(
            SampleOffset::new(offset),
            NoteNumber::new(note).expect("midi note"),
            Velocity::MAX,
        )
    }

    fn note_off(offset: u32, note: u8) -> NoteOff {
        NoteOff::new(
            SampleOffset::new(offset),
            NoteNumber::new(note).expect("midi note"),
            Velocity::MIN,
        )
    }

    fn renderer() -> (SineRenderer, VoiceCountSnapshot, HostDouble) {
        let (renderer, snapshot) = SineRenderer::new();
        (renderer, snapshot, HostDouble::new())
    }

    fn assert_same_bits(actual: &[f32], expected: &[f32]) {
        assert_eq!(actual.len(), expected.len());
        for (index, (got, want)) in actual.iter().zip(expected.iter()).enumerate() {
            assert_eq!(
                got.to_bits(),
                want.to_bits(),
                "sample {index}: {got} vs {want}"
            );
        }
    }

    #[test]
    fn gain_zero_is_silence_while_the_envelope_counts() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::SILENT);
        host.note_on(note_on(0, 69));
        let mut output = [1.0_f32; 256];
        renderer.process(&mut host, RATE, &mut output);
        assert!(output.iter().all(|sample| sample.to_bits() == 0));
        assert_eq!(voices.latest().get(), 1);
        assert_eq!(renderer.gain_base(), Gain::SILENT);
        assert_eq!(host.notes(), []);
    }

    #[test]
    fn note_69_at_unity_matches_the_dsp_sine_on_both_channels() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        let mut output = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut output);

        let mut voice = SineVoice::silent();
        voice.note_on(69);
        let mut mono = [0.0_f32; 128];
        voice.render(RATE, &mut mono);
        for (frame, sample) in mono.iter().enumerate() {
            assert_eq!(output[frame * 2].to_bits(), sample.to_bits());
            assert_eq!(output[frame * 2 + 1].to_bits(), sample.to_bits());
        }
        assert_eq!(voices.latest().get(), 1);
        assert!(mono.iter().any(|sample| sample.abs() > 0.1));
    }

    #[test]
    fn note_on_and_note_off_take_effect_at_their_offset() {
        let (mut renderer, _, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(32, 69));
        let mut output = [1.0_f32; 256];
        renderer.process(&mut host, RATE, &mut output);
        assert!(output[..64].iter().all(|sample| sample.to_bits() == 0));

        let mut voice = SineVoice::silent();
        voice.note_on(69);
        let mut tail = [0.0_f32; 96];
        voice.render(RATE, &mut tail);
        for (frame, sample) in tail.iter().enumerate() {
            assert_eq!(output[(32 + frame) * 2].to_bits(), sample.to_bits());
        }

        host.note_off(note_off(16, 69));
        let mut second = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut second);
        let mut head = [0.0_f32; 16];
        voice.render(RATE, &mut head);
        voice.note_off();
        let mut release = [0.0_f32; 112];
        voice.render(RATE, &mut release);
        for (frame, sample) in head.iter().enumerate() {
            assert_eq!(second[frame * 2].to_bits(), sample.to_bits());
        }
        for (frame, sample) in release.iter().enumerate() {
            assert_eq!(second[(16 + frame) * 2].to_bits(), sample.to_bits());
        }
    }

    #[test]
    fn phase_continues_across_process_calls() {
        let (mut renderer, _, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        let mut first = [0.0_f32; 128];
        let mut second = [0.0_f32; 128];
        renderer.process(&mut host, RATE, &mut first);
        renderer.process(&mut host, RATE, &mut second);

        let mut voice = SineVoice::silent();
        voice.note_on(69);
        let mut whole = [0.0_f32; 128];
        voice.render(RATE, &mut whole);
        assert_same_bits(&first, &stereo(&whole[..64]));
        assert_same_bits(&second, &stereo(&whole[64..]));
    }

    #[test]
    fn two_notes_match_the_sum_of_two_dsp_voices() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        host.note_on(note_on(0, 76));
        let mut output = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut output);

        let mut first = SineVoice::silent();
        let mut second = SineVoice::silent();
        first.note_on(69);
        second.note_on(76);
        let mut a = [0.0_f32; 128];
        let mut b = [0.0_f32; 128];
        first.render(RATE, &mut a);
        second.render(RATE, &mut b);
        for frame in 0..128 {
            let mixed = a[frame] + b[frame];
            assert_eq!(output[frame * 2].to_bits(), mixed.to_bits());
            assert_eq!(output[frame * 2 + 1].to_bits(), mixed.to_bits());
        }
        assert_eq!(voices.latest().get(), 2);
    }

    #[test]
    fn a_ninth_held_note_is_ignored() {
        let (mut eight, mut eight_voices) = SineRenderer::new();
        let (mut nine, mut nine_voices) = SineRenderer::new();
        let mut host_eight = HostDouble::new();
        let mut host_nine = HostDouble::new();
        host_eight.set_gain(Gain::UNITY);
        host_nine.set_gain(Gain::UNITY);
        for note in 0..8_u8 {
            host_eight.note_on(note_on(0, 60 + note));
            host_nine.note_on(note_on(0, 60 + note));
        }
        host_nine.note_on(note_on(0, 80));
        let mut block = [0.0_f32; 256];
        eight.process(&mut host_eight, RATE, &mut block);
        let mut with_ninth = [0.0_f32; 256];
        nine.process(&mut host_nine, RATE, &mut with_ninth);
        assert_same_bits(&block, &with_ninth);
        assert_eq!(eight_voices.latest().get(), 8);
        assert_eq!(nine_voices.latest().get(), 8);

        let mut later = [0.0_f32; 256];
        let mut later_ninth = [0.0_f32; 256];
        eight.process(&mut host_eight, RATE, &mut later);
        nine.process(&mut host_nine, RATE, &mut later_ninth);
        assert_same_bits(&later, &later_ninth);
    }

    #[test]
    fn a_sounding_voice_is_not_retriggered() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        let mut first = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut first);

        // The held voice keeps its envelope. The new note takes another slot.
        host.note_on(note_on(0, 69));
        let mut second = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut second);

        let mut continued = SineVoice::silent();
        continued.note_on(69);
        let mut skip = [0.0_f32; 128];
        continued.render(RATE, &mut skip);
        let mut held = [0.0_f32; 128];
        continued.render(RATE, &mut held);
        let mut fresh = SineVoice::silent();
        fresh.note_on(69);
        let mut attack = [0.0_f32; 128];
        fresh.render(RATE, &mut attack);
        for frame in 0..128 {
            let mixed = held[frame] + attack[frame];
            assert_eq!(
                second[frame * 2].to_bits(),
                mixed.to_bits(),
                "frame {frame}"
            );
            assert_eq!(second[frame * 2 + 1].to_bits(), mixed.to_bits());
        }
        assert_eq!(voices.latest().get(), 2);
    }

    #[test]
    fn gain_change_is_sample_accurate() {
        let (mut renderer, _, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        host.change_gain(GainChange::new(SampleOffset::new(40), Gain::SILENT));
        let mut output = [1.0_f32; 256];
        renderer.process(&mut host, RATE, &mut output);

        let mut voice = SineVoice::silent();
        voice.note_on(69);
        let mut mono = [0.0_f32; 128];
        voice.render(RATE, &mut mono);
        for frame in 0..40 {
            assert_eq!(output[frame * 2].to_bits(), mono[frame].to_bits());
        }
        assert!(output[80..].iter().all(|sample| sample.to_bits() == 0));
    }

    #[test]
    fn an_offset_past_the_block_does_not_start_a_voice() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(64, 69));
        let mut output = [1.0_f32; 128];
        renderer.process(&mut host, RATE, &mut output);
        assert!(output.iter().all(|sample| sample.to_bits() == 0));
        assert_eq!(voices.latest().get(), 0);
        assert_eq!(host.notes(), []);
    }

    #[test]
    fn a_finished_voice_can_be_used_again() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        for note in 0..8_u8 {
            host.note_on(note_on(0, 60 + note));
        }
        let mut block = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut block);
        assert_eq!(voices.latest().get(), 8);
        for note in 0..8_u8 {
            host.note_off(note_off(0, 60 + note));
        }
        let mut release = vec![0.0_f32; 6_000];
        renderer.process(&mut host, RATE, &mut release);
        assert_eq!(voices.latest().get(), 0);
        host.note_on(note_on(0, 69));
        renderer.process(&mut host, RATE, &mut block);
        assert_eq!(voices.latest().get(), 1);
    }

    #[test]
    fn voice_count_includes_a_voice_that_is_releasing() {
        let (mut renderer, mut voices, mut host) = renderer();
        host.set_gain(Gain::UNITY);
        host.note_on(note_on(0, 69));
        let mut block = [0.0_f32; 256];
        renderer.process(&mut host, RATE, &mut block);
        host.note_off(note_off(0, 69));
        renderer.process(&mut host, RATE, &mut block);
        assert_eq!(voices.latest().get(), 1);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn process_restores_mxcsr() {
        use crate::denormals::{mxcsr, set_mxcsr};

        let original = mxcsr();
        let cleared = original & !((1 << 15) | (1 << 6));
        set_mxcsr(cleared);
        let (mut renderer, _, mut host) = renderer();
        let mut output = [0.0_f32; 32];
        renderer.process(&mut host, RATE, &mut output);
        let after = mxcsr();
        set_mxcsr(original);
        assert_eq!(after, cleared);
    }

    #[test]
    fn saved_gain_renders_the_same_block_on_a_new_engine() {
        let (mut original, _, mut host) = renderer();
        let gain = Gain::new(0.25).expect("quarter");
        host.set_gain(gain);
        let bytes = original.save(&host);
        assert_eq!(bytes, br#"{"schema":0,"gain":0.25}"#);
        assert_eq!(original.gain_base(), Gain::SILENT);

        let mut first = [0.0_f32; 256];
        host.note_on(note_on(0, 69));
        original.process(&mut host, RATE, &mut first);

        let (mut restored, _, mut other) = renderer();
        restored.load(&mut other, &bytes).expect("schema v0");
        assert_eq!(other.gain(), gain);
        assert_eq!(restored.gain_base(), gain);
        let mut second = [0.0_f32; 256];
        other.note_on(note_on(0, 69));
        restored.process(&mut other, RATE, &mut second);
        assert_same_bits(&first, &second);
        assert!(first.iter().any(|sample| sample.abs() > 0.01));
    }

    #[test]
    fn a_rejected_blob_keeps_the_previous_gain() {
        let (mut engine, _, mut host) = renderer();
        let gain = Gain::new(0.5).expect("half");
        host.set_gain(gain);
        let mut warmup = [0.0_f32; 64];
        engine.process(&mut host, RATE, &mut warmup);
        assert_eq!(engine.gain_base(), gain);

        let rejected: &[&[u8]] = &[
            b"",
            br#"{"schema":0,"gain":0.5"#,
            br#"{"schema":1,"gain":0.2}"#,
            br#"{"schema":0,"gain":1.5}"#,
            br#"{"schema":0,"gain":0.5}{}"#,
        ];
        for bytes in rejected {
            let error = engine.load(&mut host, bytes).expect_err("rejected blob");
            assert_eq!(host.gain(), gain, "{error} from {bytes:?}");
            assert_eq!(engine.gain_base(), gain, "{bytes:?}");
        }

        let (mut control, _, mut control_host) = renderer();
        control_host.set_gain(gain);
        control.process(&mut control_host, RATE, &mut warmup);
        let mut kept = [0.0_f32; 256];
        let mut reference = [0.0_f32; 256];
        host.note_on(note_on(0, 69));
        control_host.note_on(note_on(0, 69));
        engine.process(&mut host, RATE, &mut kept);
        control.process(&mut control_host, RATE, &mut reference);
        assert_same_bits(&kept, &reference);
    }

    #[test]
    fn a_sample_accurate_change_is_not_the_saved_gain() {
        let (mut engine, _, mut host) = renderer();
        let base = Gain::new(0.5).expect("half");
        host.set_gain(base);
        host.note_on(note_on(0, 69));
        host.change_gain(GainChange::new(SampleOffset::new(32), Gain::SILENT));
        let mut automated = [0.0_f32; 256];
        engine.process(&mut host, RATE, &mut automated);
        assert_eq!(engine.gain_base(), base);
        assert!(automated[200..].iter().all(|sample| sample.to_bits() == 0));

        let bytes = engine.save(&host);
        assert_eq!(
            Patch::from_bytes(&bytes)
                .expect("schema v0")
                .gain()
                .to_bits(),
            base.get().to_bits()
        );
        // The shell stores the automated value itself. `process` still has not.
        engine.set_gain_base(Gain::SILENT);
        assert_eq!(engine.gain_base(), Gain::SILENT);

        let (mut steady, _, mut steady_host) = renderer();
        steady_host.set_gain(base);
        steady_host.note_on(note_on(0, 69));
        let mut full = [0.0_f32; 256];
        steady.process(&mut steady_host, RATE, &mut full);

        let (mut restored, _, mut restored_host) = renderer();
        restored
            .load(&mut restored_host, &bytes)
            .expect("schema v0");
        restored_host.note_on(note_on(0, 69));
        let mut block = [0.0_f32; 256];
        restored.process(&mut restored_host, RATE, &mut block);
        assert_same_bits(&block, &full);
        assert_ne!(block[200].to_bits(), automated[200].to_bits());
    }

    fn stereo(mono: &[f32]) -> Vec<f32> {
        let mut output = Vec::with_capacity(mono.len() * 2);
        for sample in mono {
            output.push(*sample);
            output.push(*sample);
        }
        output
    }
}
