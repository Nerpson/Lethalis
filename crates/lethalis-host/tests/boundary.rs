// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The host boundary the engine and the editor can be tested against.
//!
//! Written before the implementation. A build of this commit fails here
//! because the types these tests name are not in the crate yet.

use std::fs;
use std::path::Path;

use lethalis_host::{
    Gain, GainChange, Host, HostCall, HostDouble, NoteEvent, NoteNumber, NoteOff, NoteOn,
    SampleOffset, StateBlob, Velocity, VoiceCount,
};

#[test]
fn a_new_double_is_silent_and_has_recorded_nothing() {
    let host = HostDouble::new();
    assert_eq!(host.calls(), []);
    assert_eq!(host.notes(), []);
    assert_eq!(host.gain_changes(), []);
    assert_eq!(host.state(), b"");
    assert_eq!(host.gain(), Gain::SILENT);
    assert_eq!(host.gain().get(), 0.0);
    assert_eq!(host.voice_count(), VoiceCount::NONE);
    assert_eq!(host.voice_count().get(), 0);
    assert_eq!(HostDouble::default(), host);
}

#[test]
fn note_on_and_note_off_keep_their_sample_offset() {
    let mut host = HostDouble::new();
    let on = note_on(64, 69, 1.0);
    let off = note_off(128, 69, 0.0);

    host.note_on(on);
    host.note_off(off);

    assert_eq!(on.offset().samples(), 64);
    assert_eq!(on.note().get(), 69);
    assert_eq!(on.velocity().get(), 1.0);
    assert_eq!(off.offset().samples(), 128);
    assert_eq!(host.notes(), &[NoteEvent::On(on), NoteEvent::Off(off)]);
    assert_eq!(host.notes()[0].offset(), SampleOffset::new(64));
    assert_eq!(host.notes()[1].note().get(), 69);
    assert_eq!(host.notes()[1].velocity(), Velocity::MIN);
    assert_eq!(
        host.calls(),
        &[HostCall::NoteOn(on), HostCall::NoteOff(off)]
    );
}

#[test]
fn an_offset_is_not_clamped_to_a_block() {
    let mut host = HostDouble::new();
    let on = note_on(u32::MAX, 0, 0.0);
    host.note_on(on);
    assert_eq!(SampleOffset::new(u32::MAX).samples(), u32::MAX);
    assert_eq!(host.notes(), &[NoteEvent::On(on)]);
}

#[test]
fn note_numbers_stay_inside_midi() {
    assert_eq!(NoteNumber::new(0).expect("lowest").get(), 0);
    assert_eq!(NoteNumber::new(127).expect("highest").get(), 127);
    assert_eq!(NoteNumber::LOWEST.get(), 0);
    assert_eq!(NoteNumber::HIGHEST.get(), 127);

    let error = NoteNumber::new(128).expect_err("above midi");
    assert_eq!(error.to_string(), "MIDI note 128 is outside 0..=127");
}

#[test]
fn velocity_stays_inside_the_unit_interval() {
    assert_eq!(Velocity::new(0.0).expect("min").get(), 0.0);
    assert_eq!(Velocity::new(1.0).expect("max"), Velocity::MAX);
    assert_eq!(Velocity::new(-0.0).expect("negative zero"), Velocity::MIN);
    assert!(Velocity::new(-0.01).is_err());
    assert!(Velocity::new(1.0 + f32::EPSILON).is_err());
    assert!(Velocity::new(f32::NAN).is_err());
    assert!(Velocity::new(f32::INFINITY).is_err());
    assert!(Velocity::new(f32::NEG_INFINITY).is_err());
    let error = Velocity::new(1.5).expect_err("too fast");
    assert_eq!(
        error.to_string(),
        "value is outside the normalised range 0..=1"
    );
}

#[test]
fn gain_stays_inside_the_unit_interval() {
    assert_eq!(Gain::new(0.0).expect("silent"), Gain::SILENT);
    assert_eq!(Gain::new(1.0).expect("unity"), Gain::UNITY);
    assert_eq!(Gain::default(), Gain::SILENT);
    assert_eq!(Gain::new(0.8).expect("inside").get(), 0.8);
    assert!(Gain::new(-0.01).is_err());
    assert!(Gain::new(1.0 + f32::EPSILON).is_err());
    assert!(Gain::new(f32::NAN).is_err());
    assert!(Gain::new(f32::INFINITY).is_err());
    let error = Gain::new(-1.0).expect_err("negative");
    assert_eq!(
        error.to_string(),
        "value is outside the normalised range 0..=1"
    );
}

#[test]
fn the_gain_base_and_a_sample_accurate_change_stay_distinct() {
    let mut host = HostDouble::new();
    let base = Gain::new(0.25).expect("base");
    let stepped = GainChange::new(SampleOffset::new(64), Gain::UNITY);

    host.set_gain(base);
    host.change_gain(stepped);
    host.change_gain(GainChange::new(SampleOffset::new(10), Gain::SILENT));

    assert_eq!(host.gain(), base);
    assert_eq!(
        host.gain_changes(),
        &[
            stepped,
            GainChange::new(SampleOffset::new(10), Gain::SILENT),
        ]
    );
    assert_eq!(host.gain_changes()[0].offset().samples(), 64);
    assert_eq!(host.gain_changes()[0].gain(), Gain::UNITY);
    assert_eq!(
        host.calls(),
        &[
            HostCall::SetGain(base),
            HostCall::ChangeGain(stepped),
            HostCall::ChangeGain(GainChange::new(SampleOffset::new(10), Gain::SILENT)),
        ]
    );
}

#[test]
fn state_bytes_are_stored_whole_and_then_replaced() {
    let mut host = HostDouble::new();
    let first = br#"{"schema":0,"gain":2}"#;
    host.set_state(first);
    assert_eq!(host.state(), first);
    assert_eq!(host.calls(), &[HostCall::SetState(StateBlob::new(first))]);

    host.set_state(&[]);
    assert_eq!(host.state(), b"");
    assert_eq!(
        host.calls(),
        &[
            HostCall::SetState(StateBlob::new(first)),
            HostCall::SetState(StateBlob::new(&[][..])),
        ]
    );
}

#[test]
fn the_voice_count_snapshot_keeps_the_latest_publish() {
    let mut host = HostDouble::new();
    host.publish_voice_count(VoiceCount::new(8));
    host.publish_voice_count(VoiceCount::NONE);
    assert_eq!(host.voice_count().get(), 0);
    assert_eq!(
        host.calls(),
        &[
            HostCall::PublishVoiceCount(VoiceCount::new(8)),
            HostCall::PublishVoiceCount(VoiceCount::NONE),
        ]
    );
}

#[test]
fn the_boundary_does_not_drop_notes_or_cap_the_voice_count() {
    let mut host = HostDouble::new();
    for midi in 0..9 {
        host.note_on(note_on(0, 60 + midi, 1.0));
    }
    host.publish_voice_count(VoiceCount::new(9));
    assert_eq!(host.notes().len(), 9);
    assert_eq!(host.voice_count().get(), 9);
}

#[test]
fn calls_stay_in_delivery_order_across_kinds() {
    let mut host = HostDouble::new();
    let on = note_on(0, 69, 0.5);
    let gain = Gain::new(0.5).expect("gain");
    let bytes = b"blob";

    host.note_on(on);
    host.set_gain(gain);
    host.set_state(bytes);
    host.publish_voice_count(VoiceCount::new(1));
    host.note_off(note_off(32, 69, 0.0));

    assert_eq!(
        host.calls(),
        &[
            HostCall::NoteOn(on),
            HostCall::SetGain(gain),
            HostCall::SetState(StateBlob::new(bytes)),
            HostCall::PublishVoiceCount(VoiceCount::new(1)),
            HostCall::NoteOff(note_off(32, 69, 0.0)),
        ]
    );
}

#[test]
fn clear_block_drops_events_and_keeps_the_log_and_the_base() {
    let mut host = HostDouble::new();
    let on = note_on(4, 69, 1.0);
    let gain = Gain::UNITY;
    let change = GainChange::new(SampleOffset::new(4), Gain::SILENT);
    host.note_on(on);
    host.set_gain(gain);
    host.change_gain(change);
    host.set_state(b"keep");
    host.publish_voice_count(VoiceCount::new(1));

    host.clear_block();

    assert_eq!(host.notes(), []);
    assert_eq!(host.gain_changes(), []);
    assert_eq!(host.gain(), gain);
    assert_eq!(host.state(), b"keep");
    assert_eq!(host.voice_count(), VoiceCount::new(1));
    assert_eq!(
        host.calls(),
        &[
            HostCall::NoteOn(on),
            HostCall::SetGain(gain),
            HostCall::ChangeGain(change),
            HostCall::SetState(StateBlob::new(b"keep")),
            HostCall::PublishVoiceCount(VoiceCount::new(1)),
        ]
    );
}

#[test]
fn the_trait_is_object_safe() {
    let mut host = HostDouble::new();
    deliver(&mut host);
    assert_eq!(host.notes().len(), 1);
    assert_eq!(host.gain(), Gain::UNITY);
}

fn deliver(host: &mut dyn Host) {
    host.note_on(note_on(0, 69, 1.0));
    host.set_gain(Gain::UNITY);
}

#[test]
fn the_crate_names_no_format_and_depends_on_no_sibling() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("manifest");
    assert!(
        !manifest.contains("[dependencies]") && !manifest.contains("[dev-dependencies]"),
        "lethalis-host must not take a dependency"
    );

    let mut files = vec![root.join("Cargo.toml")];
    collect_files(&root.join("src"), &mut files);
    collect_files(&root.join("tests"), &mut files);

    let banned = [
        joined(&["cla", "ck"]),
        joined(&["clap-", "wrapper"]),
        joined(&["clap_", "wrapper"]),
        joined(&["ic", "ed"]),
    ];
    let siblings = [
        "engine", "gui", "dsp", "patch", "plugin", "simd", "assets", "widgets",
    ];

    for path in files {
        let text = fs::read_to_string(&path).expect("source");
        let lower = text.to_ascii_lowercase();
        for name in &banned {
            assert!(
                !lower.contains(name),
                "{} contains a banned name: {name}",
                path.display()
            );
        }
        for sibling in siblings {
            let snake = format!("lethalis_{sibling}");
            let kebab = format!("lethalis-{sibling}");
            assert!(
                !text.contains(&snake) && !text.contains(&kebab),
                "{} depends on {kebab}",
                path.display()
            );
        }
    }
}

fn note_on(offset: u32, note: u8, velocity: f32) -> NoteOn {
    NoteOn::new(SampleOffset::new(offset), midi(note), velocity_of(velocity))
}

fn note_off(offset: u32, note: u8, velocity: f32) -> NoteOff {
    NoteOff::new(SampleOffset::new(offset), midi(note), velocity_of(velocity))
}

fn midi(note: u8) -> NoteNumber {
    NoteNumber::new(note).expect("midi note")
}

fn velocity_of(value: f32) -> Velocity {
    Velocity::new(value).expect("velocity")
}

fn joined(parts: &[&str]) -> String {
    parts.concat()
}

fn collect_files(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).expect("crate directory");
    for entry in entries {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}
