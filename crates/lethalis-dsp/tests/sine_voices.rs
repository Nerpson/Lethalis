// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Behaviour of the scalar eight-voice sine.
//!
//! The cross-rate checks compare a held note with the ideal sample in the
//! `lethalis_dsp::sine` module docs. Block splits are bit-exact.

use lethalis_dsp::sine::{
    ATTACK_SECS, RELEASE_SECS, SAMPLE_RATE_TOLERANCE, SineVoice, VOICE_COUNT, midi_note_frequency,
    render_eight,
};

const STUDIO_RATES: [f32; 3] = [44_100.0, 48_000.0, 96_000.0];
const HELD_NOTES: [u8; 3] = [57, 69, 81];
/// 100 ms, so each studio rate lands on an integer frame count.
const HELD_FRAMES: [usize; 3] = [4_410, 4_800, 9_600];

#[test]
fn midi_note_69_is_a440() {
    assert_eq!(midi_note_frequency(69).to_bits(), 440.0_f32.to_bits());
}

#[test]
fn octaves_around_a4_are_exact() {
    assert_eq!(midi_note_frequency(57).to_bits(), 220.0_f32.to_bits());
    assert_eq!(midi_note_frequency(81).to_bits(), 880.0_f32.to_bits());
}

#[test]
fn midi_notes_are_finite_and_strictly_increasing() {
    let mut previous = 0.0_f32;
    for note in 0..=127_u8 {
        let hz = midi_note_frequency(note);
        assert!(hz.is_finite(), "note {note} is {hz}");
        assert!(hz > previous, "note {note} is {hz}, previous {previous}");
        previous = hz;
    }
}

#[test]
fn idle_voice_is_silent() {
    let mut voice = SineVoice::silent();
    assert!(!voice.is_sounding());
    voice.note_off();
    let mut block = [1.0_f32; 32];
    voice.render(48_000.0, &mut block);
    assert_exact_zero(&block);
    assert!(!voice.is_sounding());
}

#[test]
fn phase_is_bit_exact_across_blocks() {
    let mut split = SineVoice::silent();
    split.note_on(69);
    let mut ignored = [0.0_f32; 0];
    split.render(48_000.0, &mut ignored);
    let mut first = [0.0_f32; 64];
    let mut second = [0.0_f32; 64];
    split.render(48_000.0, &mut first);
    split.render(48_000.0, &mut second);

    let mut whole = SineVoice::silent();
    whole.note_on(69);
    let mut both = [0.0_f32; 128];
    whole.render(48_000.0, &mut both);

    assert_same_bits(&first, &both[..64]);
    assert_same_bits(&second, &both[64..]);
    assert!(
        both.iter().any(|sample| sample.abs() > 0.1),
        "a held note stays silent"
    );
}

#[test]
fn held_note_matches_the_ideal_at_three_rates() {
    for &note in &HELD_NOTES {
        for (&rate, &frames) in STUDIO_RATES.iter().zip(HELD_FRAMES.iter()) {
            let rendered = render_blocked(note, rate, frames);
            let error = max_ideal_error(note, rate, &rendered);
            assert!(
                error <= f64::from(SAMPLE_RATE_TOLERANCE),
                "note {note} at {rate} Hz over {frames} frames: max abs error {error}"
            );
            assert!(
                rendered.iter().any(|sample| sample.abs() > 0.5),
                "note {note} at {rate} never reached half scale"
            );
        }
    }
}

#[test]
fn forty_eight_kilohertz_matches_ninety_six_at_the_same_times() {
    for &note in &HELD_NOTES {
        let at_48 = render_blocked(note, 48_000.0, 4_800);
        let at_96 = render_blocked(note, 96_000.0, 9_600);
        let mut error = 0.0_f64;
        for (index, sample) in at_48.iter().enumerate() {
            let same_time = at_96[index * 2];
            error = error.max((f64::from(*sample) - f64::from(same_time)).abs());
        }
        assert!(
            error <= f64::from(SAMPLE_RATE_TOLERANCE),
            "note {note}: 48 kHz vs 96 kHz max abs error {error}"
        );
        assert!(
            at_48.iter().any(|sample| sample.abs() > 0.5),
            "note {note} stayed silent at 48 kHz"
        );
    }
}

#[test]
fn sustain_reaches_full_scale_and_attack_does_not() {
    let mut voice = SineVoice::silent();
    voice.note_on(69);
    // 2 ms at 48 kHz. The envelope is still under 0.5, so the sine is too.
    let mut attack = [0.0_f32; 96];
    voice.render(48_000.0, &mut attack);
    let attack_peak = peak(&attack);
    assert!(attack_peak < 0.5, "attack peak {attack_peak}");
    assert_eq!(attack[0].to_bits(), 0.0_f32.to_bits());

    let mut sustain = [0.0_f32; 2_000];
    voice.render(48_000.0, &mut sustain);
    let sustain_peak = peak(&sustain);
    assert!(
        sustain_peak > 0.99,
        "sustain peak {sustain_peak} after a 5 ms attack"
    );
    assert!(voice.is_sounding());
}

#[test]
fn release_from_sustain_matches_forty_milliseconds() {
    let full = release_frames(1_000);
    // 40 ms at 48 kHz is 1920 samples. The `f64` steps land within one sample.
    assert!((f64::from(RELEASE_SECS) - 0.040).abs() < 1.0e-6);
    let nominal = 0.040_f64 * 48_000.0;
    let full_f64 = f64::from(u32::try_from(full).expect("release frame count"));
    assert!(
        (full_f64 - nominal).abs() <= 1.0,
        "{full} release frames, nominal {nominal}"
    );

    let mut voice = SineVoice::silent();
    voice.note_on(69);
    let mut warmup = vec![0.0_f32; 1_000];
    voice.render(48_000.0, &mut warmup);
    voice.note_off();
    let mut during = vec![0.0_f32; full - 1];
    voice.render(48_000.0, &mut during);
    assert!(voice.is_sounding(), "release finished a sample early");
    let mut last = [0.0_f32; 1];
    voice.render(48_000.0, &mut last);
    assert!(!voice.is_sounding(), "release was still open after 40 ms");
    let mut tail = [1.0_f32; 64];
    voice.render(48_000.0, &mut tail);
    assert_exact_zero(&tail);
}

#[test]
fn release_from_mid_attack_uses_the_full_scale_rate() {
    let full = release_frames(1_000);
    // 2.5 ms at 48 kHz, halfway through the 5 ms attack.
    // 120 frames at 48 kHz is 2.5 ms, inside the 5 ms attack.
    let halfway_secs = 120.0 / 48_000.0;
    assert!(halfway_secs < f64::from(ATTACK_SECS));
    let partial = release_frames(120);
    assert!(partial > 1, "mid-attack release ended immediately");
    assert!(
        partial < full,
        "mid-attack release took {partial} frames, full scale took {full}"
    );
}

#[test]
fn retrigger_restarts_phase_and_level() {
    let mut voice = SineVoice::silent();
    voice.note_on(69);
    let mut warmup = [0.0_f32; 500];
    voice.render(48_000.0, &mut warmup);
    voice.note_off();
    let mut decaying = [0.0_f32; 100];
    voice.render(48_000.0, &mut decaying);
    assert!(voice.is_sounding());

    voice.note_on(69);
    let mut restarted = [0.0_f32; 128];
    voice.render(48_000.0, &mut restarted);

    let mut fresh = SineVoice::silent();
    fresh.note_on(69);
    let mut expected = [0.0_f32; 128];
    fresh.render(48_000.0, &mut expected);

    assert_same_bits(&restarted, &expected);
    assert_eq!(restarted[0].to_bits(), 0.0_f32.to_bits());
    assert!(restarted.iter().any(|sample| sample.abs() > 0.01));
}

#[test]
fn invalid_sample_rate_does_not_advance_the_voice() {
    let rates = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        0.0,
        -1.0,
        -48_000.0,
    ];
    for rate in rates {
        let mut voice = SineVoice::silent();
        voice.note_on(69);
        let mut skipped = [1.0_f32; 32];
        voice.render(rate, &mut skipped);
        assert_exact_zero(&skipped);
        assert!(voice.is_sounding());

        let mut actual = [0.0_f32; 64];
        voice.render(48_000.0, &mut actual);
        let mut fresh = SineVoice::silent();
        fresh.note_on(69);
        let mut expected = [0.0_f32; 64];
        fresh.render(48_000.0, &mut expected);
        assert_same_bits(&actual, &expected);
        assert!(actual.iter().any(|sample| sample.abs() > 0.01));
    }
}

#[test]
fn output_stays_finite_across_a_property_grid() {
    let mut audible = SineVoice::silent();
    audible.note_on(69);
    let mut held = [0.0_f32; 256];
    audible.render(48_000.0, &mut held);
    assert!(
        held.iter().any(|sample| sample.abs() > 0.1),
        "a held A4 at 48 kHz is silent"
    );

    let notes = [0_u8, 1, 32, 60, 69, 96, 127];
    let rates = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MIN_POSITIVE,
        -48_000.0,
        -1.0,
        0.0,
        1.0,
        8_000.0,
        22_050.0,
        44_100.0,
        48_000.0,
        96_000.0,
        192_000.0,
        f32::MAX,
    ];
    let blocks = [1_usize, 7, 64, 128];
    for &note in &notes {
        for &rate in &rates {
            for &block in &blocks {
                assert_gate_patterns_finite(note, rate, block);
            }
        }
    }
    assert_long_renders_stay_finite_and_release_to_zero();
}

#[test]
fn render_eight_mixes_the_eight_voices() {
    assert_eq!(VOICE_COUNT, 8);
    let notes = [48_u8, 52, 55, 60, 64, 67, 72, 76];
    let mut bank = [SineVoice::silent(); VOICE_COUNT];
    for (voice, note) in bank.iter_mut().zip(notes) {
        voice.note_on(note);
    }
    let mut mixed = vec![0.0_f32; 128];
    let mut separate = bank;
    render_eight(&mut bank, 48_000.0, &mut mixed);

    let mut sum = vec![0.0_f32; mixed.len()];
    for voice in &mut separate {
        let mut part = vec![0.0_f32; mixed.len()];
        voice.render(48_000.0, &mut part);
        for (accumulated, sample) in sum.iter_mut().zip(part) {
            *accumulated += sample;
        }
    }
    assert_same_bits(&mixed, &sum);
    assert!(mixed.iter().any(|sample| sample.abs() > 0.1));

    let mut one = [SineVoice::silent(); VOICE_COUNT];
    one[3].note_on(69);
    let mut from_bank = vec![0.0_f32; 128];
    let mut solo = one;
    render_eight(&mut one, 48_000.0, &mut from_bank);
    let mut from_voice = vec![0.0_f32; 128];
    solo[3].render(48_000.0, &mut from_voice);
    assert_same_bits(&from_bank, &from_voice);
}

fn release_frames(warmup: usize) -> usize {
    let mut voice = SineVoice::silent();
    voice.note_on(69);
    let mut warmup_block = vec![0.0_f32; warmup];
    voice.render(48_000.0, &mut warmup_block);
    voice.note_off();
    let mut frames = 0_usize;
    let mut sample = [0.0_f32; 1];
    while voice.is_sounding() {
        voice.render(48_000.0, &mut sample);
        frames += 1;
        assert!(frames < 10_000, "release never finished");
    }
    frames
}

fn render_blocked(note: u8, sample_rate: f32, frames: usize) -> Vec<f32> {
    let mut voice = SineVoice::silent();
    voice.note_on(note);
    let mut output = vec![0.0_f32; frames];
    let mut offset = 0_usize;
    while offset < frames {
        let end = offset.saturating_add(64).min(frames);
        voice.render(sample_rate, &mut output[offset..end]);
        offset = end;
    }
    output
}

fn ideal_held(note: u8, sample_rate: f32, index: usize) -> f64 {
    let n = f64::from(u32::try_from(index).expect("frame index fits in u32"));
    let rate = f64::from(sample_rate);
    let hz = 440.0_f64 * 2.0_f64.powf((f64::from(note) - 69.0) / 12.0);
    let level = (n / (rate * f64::from(ATTACK_SECS))).min(1.0);
    let phase = (n * hz / rate).rem_euclid(1.0);
    (phase * std::f64::consts::TAU).sin() * level
}

fn max_ideal_error(note: u8, sample_rate: f32, actual: &[f32]) -> f64 {
    let mut max = 0.0_f64;
    for (index, sample) in actual.iter().enumerate() {
        let error = (f64::from(*sample) - ideal_held(note, sample_rate, index)).abs();
        max = max.max(error);
    }
    max
}

fn assert_gate_patterns_finite(note: u8, rate: f32, block: usize) {
    let mut buffer = [0.0_f32; 128];
    let count = block.min(buffer.len());
    let samples = &mut buffer[..count];

    let mut held = SineVoice::silent();
    held.note_on(note);
    held.render(rate, samples);
    assert_finite(samples, note, rate, "held");

    let mut released = SineVoice::silent();
    released.note_on(note);
    released.note_off();
    released.render(rate, samples);
    assert_finite(samples, note, rate, "note off before the block");

    let mut split = SineVoice::silent();
    split.note_on(note);
    let mid = count / 2;
    split.render(rate, &mut samples[..mid]);
    split.note_off();
    split.render(rate, &mut samples[mid..]);
    assert_finite(samples, note, rate, "note off inside the block");

    let mut retriggered = SineVoice::silent();
    retriggered.note_on(note);
    retriggered.render(rate, samples);
    retriggered.note_on(note);
    retriggered.render(rate, samples);
    assert_finite(samples, note, rate, "retrigger");
}

fn assert_long_renders_stay_finite_and_release_to_zero() {
    let notes = [0_u8, 69, 127];
    let rates = [44_100.0_f32, 48_000.0, 96_000.0];
    for &note in &notes {
        for &rate in &rates {
            let mut voice = SineVoice::silent();
            voice.note_on(note);
            let mut chunk = [0.0_f32; 256];
            // One second, in chunks, so the phase wraps many times.
            let frames = second_frames(rate);
            let mut rendered = 0_usize;
            while rendered < frames {
                voice.render(rate, &mut chunk);
                assert_finite(&chunk, note, rate, "one second held");
                rendered += chunk.len();
            }
            voice.note_off();
            // 100 ms is longer than the 40 ms release, so the tail is idle.
            let release_frames = second_frames(rate) / 10;
            rendered = 0;
            while rendered < release_frames {
                voice.render(rate, &mut chunk);
                assert_finite(&chunk, note, rate, "release");
                rendered += chunk.len();
            }
            assert!(
                !voice.is_sounding(),
                "note {note} at {rate} Hz was still sounding after the release window"
            );
            voice.render(rate, &mut chunk);
            assert_exact_zero(&chunk);
        }
    }
}

fn second_frames(sample_rate: f32) -> usize {
    match sample_rate.to_bits() {
        bits if bits == 44_100.0_f32.to_bits() => 44_100,
        bits if bits == 48_000.0_f32.to_bits() => 48_000,
        bits if bits == 96_000.0_f32.to_bits() => 96_000,
        _ => panic!("unexpected rate {sample_rate}"),
    }
}

fn assert_finite(samples: &[f32], note: u8, rate: f32, stage: &str) {
    for (index, sample) in samples.iter().enumerate() {
        assert!(
            sample.is_finite(),
            "note {note} at {rate} Hz during {stage}: sample {index} is {sample}"
        );
    }
}

fn assert_exact_zero(samples: &[f32]) {
    for (index, sample) in samples.iter().enumerate() {
        assert_eq!(
            sample.to_bits(),
            0.0_f32.to_bits(),
            "sample {index} is {sample}"
        );
    }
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

fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0_f32, |max, sample| max.max(sample.abs()))
}
