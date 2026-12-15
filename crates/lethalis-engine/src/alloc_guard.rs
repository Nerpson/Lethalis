// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Allocation guard for the audio callback.
//!
//! `assert_no_alloc` 1.1.2 is a dev-dependency of this crate, and of the
//! CLAP tests in `lethalis-plugin`. Debug test builds install its allocator
//! (see the crate root) and wrap
//! [`SineRenderer::process`](crate::SineRenderer::process). A debug or
//! release build of the plugin does not link it: the plugin manifest names
//! the crate only under `[dev-dependencies]`. ADR-0006 is the licence
//! decision.

#[cfg(debug_assertions)]
use assert_no_alloc::{assert_no_alloc, reset_violation_count, violation_count};

#[cfg(debug_assertions)]
#[test]
fn process_passes_the_allocation_guard() {
    use crate::SineRenderer;
    use lethalis_host::{
        Gain, GainChange, Host, HostDouble, NoteNumber, NoteOff, NoteOn, SampleOffset, Velocity,
    };

    let (mut renderer, _voices) = SineRenderer::new();
    let mut host = HostDouble::new();
    let mut output = [0.0_f32; 256];
    let note = NoteNumber::new(69).expect("A4");
    reset_violation_count();
    let before = violation_count();

    // The host double records these calls and may allocate. The guard wraps
    // only `process`, which is the audio callback.
    host.set_gain(Gain::UNITY);
    host.note_on(NoteOn::new(SampleOffset::new(0), note, Velocity::MAX));
    assert_no_alloc(|| renderer.process(&mut host, 48_000.0, &mut output));

    host.note_off(NoteOff::new(SampleOffset::new(0), note, Velocity::MIN));
    assert_no_alloc(|| renderer.process(&mut host, 48_000.0, &mut output));

    host.change_gain(GainChange::new(SampleOffset::new(8), Gain::SILENT));
    assert_no_alloc(|| renderer.process(&mut host, 48_000.0, &mut output));

    assert_eq!(violation_count(), before, "process allocated or freed");
}

#[cfg(debug_assertions)]
#[test]
fn process_does_not_parse_the_state_blob() {
    use crate::SineRenderer;
    use lethalis_host::{Gain, Host, HostDouble, NoteNumber, NoteOn, SampleOffset, Velocity};

    let (mut renderer, _voices) = SineRenderer::new();
    let mut host = HostDouble::new();
    host.set_gain(Gain::UNITY);
    // A schema v0 blob for silence. `process` must not apply it.
    host.set_state(br#"{"schema":0,"gain":0.0}"#);
    host.note_on(NoteOn::new(
        SampleOffset::new(0),
        NoteNumber::new(69).expect("A4"),
        Velocity::MAX,
    ));
    let mut output = [0.0_f32; 256];
    reset_violation_count();
    let before = violation_count();
    assert_no_alloc(|| renderer.process(&mut host, 48_000.0, &mut output));
    assert_eq!(
        violation_count(),
        before,
        "process parsed the state blob or otherwise allocated"
    );
    assert_eq!(renderer.gain_base(), Gain::UNITY);
    assert!(
        output.iter().any(|sample| sample.abs() > 0.1),
        "process applied the silence stored in the state blob"
    );

    // Parsing happens here, outside the callback.
    renderer
        .load(&mut host, br#"{"schema":0,"gain":0.0}"#)
        .expect("schema v0");
    assert_eq!(host.gain(), Gain::SILENT);
    assert_eq!(renderer.gain_base(), Gain::SILENT);
}

#[cfg(debug_assertions)]
#[test]
fn box_inside_the_guard_increments_the_violation_count() {
    reset_violation_count();
    let before = violation_count();
    assert_no_alloc(|| {
        let boxed = Box::new(1_u64);
        std::hint::black_box(boxed);
    });
    let after = violation_count();
    assert!(
        after > before,
        "a Box inside the guard must increment the violation count, before {before}, after {after}"
    );
}

#[test]
fn the_guard_crate_is_an_engine_dev_dependency() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = section(manifest, "[dependencies]");
    let dev_dependencies = section(manifest, "[dev-dependencies]");
    assert!(
        !dependencies.contains("assert_no_alloc"),
        "assert_no_alloc must not be a normal dependency"
    );
    assert!(
        dev_dependencies.contains("assert_no_alloc"),
        "assert_no_alloc must be a dev-dependency of lethalis-engine"
    );
    assert!(
        dev_dependencies.contains("=1.1.2"),
        "the dev-dependency must be assert_no_alloc 1.1.2"
    );
}

#[test]
fn a_plugin_build_does_not_link_the_guard_crate() {
    let manifest = include_str!("../../lethalis-plugin/Cargo.toml");
    let dependencies = section(manifest, "[dependencies]");
    assert!(
        !dependencies.contains("assert_no_alloc"),
        "a debug or release build of the plugin must not link assert_no_alloc"
    );
    let dev_dependencies = section(manifest, "[dev-dependencies]");
    assert!(
        dev_dependencies.contains("assert_no_alloc"),
        "the CLAP process test needs assert_no_alloc as a dev-dependency"
    );
    assert!(
        dev_dependencies.contains("=1.1.2"),
        "the plugin's test dependency must be assert_no_alloc 1.1.2"
    );
}

#[test]
fn deny_toml_carves_out_bsd_1_clause_for_the_guard_crate_only() {
    let deny = include_str!("../../../deny.toml");
    let allow = array_after(deny, "allow");
    assert!(
        !allow.contains("BSD-1-Clause"),
        "BSD-1-Clause must not join the global allow list"
    );
    let exceptions = array_after(deny, "exceptions");
    assert!(
        exceptions.contains("BSD-1-Clause"),
        "the exception must allow BSD-1-Clause"
    );
    assert!(
        exceptions.contains("assert_no_alloc@1.1.2"),
        "the exception must name assert_no_alloc 1.1.2 only"
    );
}

#[test]
fn the_lockfile_resolves_the_released_guard_crate() {
    let lock = include_str!("../../../Cargo.lock");
    let version = package_version(lock, "assert_no_alloc");
    assert_eq!(version, "1.1.2");
}

fn section<'a>(manifest: &'a str, header: &str) -> &'a str {
    let needle = format!("\n{header}");
    let start = manifest
        .find(&needle)
        .map(|index| index + 1)
        .or_else(|| manifest.starts_with(header).then_some(0))
        .unwrap_or_else(|| panic!("manifest has no {header}"));
    let body = &manifest[start + header.len()..];
    let end = body.find("\n[").unwrap_or(body.len());
    &body[..end]
}

fn array_after<'a>(text: &'a str, key: &str) -> &'a str {
    let needle = format!("{key} = [");
    let start = text
        .find(&needle)
        .unwrap_or_else(|| panic!("missing `{needle}`"));
    let rest = &text[start + needle.len() - 1..];
    let mut depth = 0_i32;
    for (index, character) in rest.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[..=index];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed array `{key}`");
}

fn package_version<'a>(lock: &'a str, name: &str) -> &'a str {
    let needle = format!("name = \"{name}\"");
    let start = lock
        .find(&needle)
        .unwrap_or_else(|| panic!("Cargo.lock has no {name}"));
    let rest = &lock[start + needle.len()..];
    let version_key = "version = \"";
    let version_at = rest
        .find(version_key)
        .unwrap_or_else(|| panic!("{name} has no version"));
    let version = &rest[version_at + version_key.len()..];
    let end = version
        .find('"')
        .unwrap_or_else(|| panic!("{name} version is not quoted"));
    &version[..end]
}
