// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linux validators, before the command exists.
//!
//! clap-validator 0.3.2 and pluginval 1.0.4 are released binaries. Skipped
//! preset-discovery tests are allowed. A failed test is not.

use std::path::Path;

#[test]
fn the_validators_are_the_pinned_releases() {
    let pins = xtask::validator_pins();
    assert_eq!(pins.clap_validator, "0.3.2");
    assert_eq!(pins.pluginval, "1.0.4");
    assert_eq!(pins.strictness, 10);
    assert!(
        pins.clap_validator_archive
            .contains("clap-validator-0.3.2-ubuntu-18.04.tar.gz"),
        "the CLAP validator archive is the 0.3.2 Linux release"
    );
    assert!(
        pins.pluginval_archive.contains("pluginval_Linux.zip"),
        "pluginval is the 1.0.4 Linux release"
    );
    assert!(pins.pluginval_archive.contains("v1.0.4"));
}

#[test]
fn clap_validator_allows_skips_and_refuses_failures() {
    let ok = "\
21 tests run, 18 passed, 0 failed, 3 skipped, 0 warnings
";
    xtask::require_clap_validator_report(ok).expect("skips are allowed");

    let failed = "\
21 tests run, 17 passed, 1 failed, 3 skipped, 0 warnings
";
    let error = xtask::require_clap_validator_report(failed).expect_err("a failure");
    assert!(error.contains("failed"));
}

#[test]
fn pluginval_strictness_10_must_pass_and_open_the_editor() {
    let opened = "\
Starting test: Open editor whilst processing...
SUCCESS
ALL TESTS PASSED
";
    xtask::require_pluginval_report(opened, true).expect("editor opened");

    let skipped_gui = "\
ALL TESTS PASSED
--skip-gui-tests
";
    let error = xtask::require_pluginval_report(skipped_gui, true).expect_err("gui skipped");
    assert!(error.contains("editor"));

    let failed = "\
FAILED!!  1 test failed, out of a total of 2
";
    let error = xtask::require_pluginval_report(failed, false).expect_err("pluginval failed");
    assert!(error.contains("failed"));
}

#[test]
fn steinberg_validator_runs_on_the_bundle_directory() {
    let plugin = Path::new("target/clap-wrapper/Release/Lethalis.vst3");
    let binary = Path::new("target/clap-wrapper/validator-build/bin/Debug/validator");
    let pluginval = xtask::pluginval_arguments(plugin);
    assert!(pluginval.iter().any(|arg| arg == "--strictness-level"));
    assert!(pluginval.iter().any(|arg| arg == "10"));
    assert!(!pluginval.iter().any(|arg| arg == "--skip-gui-tests"));
    // pluginval 1.0.4 on Linux passes the `.so` inside the bundle to
    // Steinberg's validator, which then rejects it. The released flag
    // cannot succeed here, so the same binary is run on the bundle.
    assert!(!pluginval.iter().any(|arg| arg == "--vst3validator"));

    let direct = xtask::steinberg_validator_arguments(plugin, binary);
    assert!(direct.iter().any(|arg| {
        Path::new(arg)
            .extension()
            .is_some_and(|extension| extension == "vst3")
    }));
    assert!(direct.iter().all(|arg| {
        Path::new(arg)
            .extension()
            .is_none_or(|extension| extension != "so")
    }));
    assert!(
        !xtask::validator_pins()
            .clap_validator_archive
            .contains("vst3sdk"),
        "this job does not download the VST3 SDK"
    );
    xtask::require_steinberg_validator_report("Result: 47 tests passed, 0 tests failed\n", true)
        .expect("zero failures");
    assert!(
        xtask::require_steinberg_validator_report(
            "Result: 46 tests passed, 1 tests failed\n",
            false,
        )
        .is_err()
    );
}
