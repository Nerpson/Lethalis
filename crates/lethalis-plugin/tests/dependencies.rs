// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dependency and identity locks for the CLAP shell.
//!
//! Written before the shell. clack 0.2.0 has to be a normal dependency of
//! this crate only, taken from crates.io as released, and `identity.rs` has
//! to stay the only Rust copy of the CLAP id and feature strings.

use std::fs;
use std::path::Path;

#[test]
fn clack_0_2_0_is_a_normal_dependency_of_the_plugin_only() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies = section(manifest, "[dependencies]");
    let dev_dependencies = section(manifest, "[dev-dependencies]");
    assert!(
        dependencies.contains("clack-plugin") && dependencies.contains("=0.2.0"),
        "clack-plugin 0.2.0 must be a normal dependency"
    );
    assert!(
        dependencies.contains("clack-extensions") && dependencies.contains("=0.2.0"),
        "clack-extensions 0.2.0 must be a normal dependency"
    );
    assert!(
        !dependencies.contains("clack-host"),
        "the in-process host must not ship in the plugin"
    );
    assert!(
        dev_dependencies.contains("clack-host") && dev_dependencies.contains("=0.2.0"),
        "clack-host 0.2.0 must be a dev-dependency for the in-process test"
    );
    let lib = section(manifest, "[lib]");
    assert!(
        lib.contains("cdylib") && lib.contains("rlib"),
        "the CLAP artifact is a cdylib, and the in-process test links the rlib"
    );

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let engine = fs::read_to_string(root.join("crates/lethalis-engine/Cargo.toml"))
        .expect("engine manifest");
    let gui =
        fs::read_to_string(root.join("crates/lethalis-gui/Cargo.toml")).expect("gui manifest");
    assert!(
        !engine.contains("clack"),
        "lethalis-engine must not name clack"
    );
    assert!(!gui.contains("clack"), "lethalis-gui must not name clack");

    let workspace = fs::read_to_string(root.join("Cargo.toml")).expect("workspace manifest");
    assert!(
        !workspace.contains("[patch]"),
        "the workspace must not patch a dependency"
    );

    let lock = fs::read_to_string(root.join("Cargo.lock")).expect("lockfile");
    for name in ["clack-plugin", "clack-extensions", "clack-host"] {
        let block = package_block(&lock, name);
        assert!(
            block.contains("version = \"0.2.0\""),
            "{name} must resolve to 0.2.0"
        );
        assert!(
            block.contains("registry+https://github.com/rust-lang/crates.io-index"),
            "{name} must come from crates.io as released"
        );
        assert!(!block.contains("git+"), "{name} must not be a git source");
    }
}

#[test]
fn the_shell_does_not_turn_on_wrapper_note_expressions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = Vec::new();
    collect_rust(&root.join("crates"), &mut sources);
    collect_rust(&root.join("xtask"), &mut sources);
    for path in &sources {
        let text = fs::read_to_string(path).expect("rust source");
        assert!(
            !text.contains("CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS"),
            "{} enables every note expression",
            path.display()
        );
        assert!(
            !text.contains("PluginAsVST3"),
            "{} registers the wrapper note-expression mask",
            path.display()
        );
    }
}

#[test]
fn identity_rs_is_the_only_rust_copy_of_the_clap_id_and_features() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = Vec::new();
    collect_rust(&root.join("crates"), &mut sources);
    collect_rust(&root.join("xtask"), &mut sources);
    let needles = [
        "com.nerpson.lethalis",
        "\"instrument\"",
        "\"synthesizer\"",
        "\"stereo\"",
    ];
    let mut identity_hits = 0_usize;
    for path in &sources {
        let text = fs::read_to_string(path).expect("rust source");
        let is_identity = path.ends_with("crates/lethalis-plugin/src/identity.rs");
        for needle in needles {
            if !text.contains(needle) {
                continue;
            }
            if is_identity {
                identity_hits += 1;
                continue;
            }
            panic!(
                "{} copies `{needle}`; identity.rs is the only copy",
                path.display()
            );
        }
    }
    assert_eq!(
        identity_hits,
        needles.len(),
        "identity.rs must still contain the CLAP id and the three feature strings"
    );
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

fn package_block<'a>(lock: &'a str, name: &str) -> &'a str {
    let needle = format!("name = \"{name}\"");
    let start = lock
        .find(&needle)
        .unwrap_or_else(|| panic!("Cargo.lock has no {name}"));
    let rest = &lock[start..];
    let end = rest[needle.len()..]
        .find("\n[[package]]")
        .map_or(rest.len(), |index| index + needle.len());
    &rest[..end]
}

fn collect_rust(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|_| panic!("read {}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|_| panic!("read {}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|name| name.to_str());
            if matches!(name, Some("tests" | "target")) {
                continue;
            }
            collect_rust(&path, out);
            continue;
        }
        if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}
