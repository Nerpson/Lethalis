// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Run the released Linux validators on the built CLAP and VST3.
//!
//! clap-validator 0.3.2 and pluginval 1.0.4 are downloaded as released
//! archives. Nothing here patches them. Steinberg's validator is the binary
//! built from the VST3 SDK that `wrap` already fetched. This module does
//! not clone that SDK again, and it does not sign the bundles.
//!
//! # Real-time safety
//!
//! None of this runs on the audio thread.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use lethalis_plugin::identity::{FILE_CLAP, FILE_VST3};

/// Released validator versions and the archives they come from.
pub struct ValidatorPins {
    /// clap-validator version.
    pub clap_validator: &'static str,
    /// pluginval version.
    pub pluginval: &'static str,
    /// pluginval strictness. Ten is the thorough run.
    pub strictness: u8,
    /// URL of the clap-validator Linux archive.
    pub clap_validator_archive: &'static str,
    /// URL of the pluginval Linux archive.
    pub pluginval_archive: &'static str,
}

/// The validators this job runs.
#[must_use]
pub fn validator_pins() -> ValidatorPins {
    ValidatorPins {
        clap_validator: "0.3.2",
        pluginval: "1.0.4",
        strictness: 10,
        clap_validator_archive: "https://github.com/free-audio/clap-validator/releases/download/0.3.2/clap-validator-0.3.2-ubuntu-18.04.tar.gz",
        pluginval_archive: "https://github.com/Tracktion/pluginval/releases/download/v1.0.4/pluginval_Linux.zip",
    }
}

/// Accept a clap-validator report with zero failures.
///
/// Skipped tests, including the preset-discovery factory, are allowed.
///
/// # Errors
///
/// Returns an error when the summary is missing or the failed count is not
/// zero.
pub fn require_clap_validator_report(output: &str) -> Result<(), String> {
    let mut saw_summary = false;
    for line in output.lines() {
        let Some(summary) = clap_summary(line.trim()) else {
            continue;
        };
        saw_summary = true;
        if summary.failed != 0 {
            return Err(format!(
                "clap-validator reported {} failed ({} passed, {} skipped)",
                summary.failed, summary.passed, summary.skipped
            ));
        }
    }
    if saw_summary {
        Ok(())
    } else {
        Err("clap-validator did not print its summary".to_owned())
    }
}

struct ClapSummary {
    passed: u32,
    failed: u32,
    skipped: u32,
}

fn clap_summary(line: &str) -> Option<ClapSummary> {
    let mut passed = None;
    let mut failed = None;
    let mut skipped = None;
    for part in line.split(", ") {
        let mut words = part.split_whitespace();
        let count: u32 = words.next()?.parse().ok()?;
        match words.next()? {
            "passed" => passed = Some(count),
            "failed" => failed = Some(count),
            "skipped" => skipped = Some(count),
            _ => {}
        }
    }
    Some(ClapSummary {
        passed: passed?,
        failed: failed?,
        skipped: skipped?,
    })
}

/// Accept a pluginval report that passed and opened the editor.
///
/// # Errors
///
/// Returns an error when pluginval failed, or when the editor was not opened
/// whilst processing.
pub fn require_pluginval_report(output: &str, success: bool) -> Result<(), String> {
    if !success || output.contains("FAILED!!") || output.contains("test failed") {
        return Err("pluginval failed".to_owned());
    }
    if !output.contains("Open editor whilst processing") {
        return Err("pluginval did not open the editor whilst processing".to_owned());
    }
    Ok(())
}

/// Arguments for one pluginval run.
///
/// GUI tests stay on. `--vst3validator` is not passed: pluginval 1.0.4 on
/// Linux hands Steinberg's validator the `.so` inside the bundle, and that
/// released validator rejects the file. [`steinberg_validator_arguments`]
/// runs the same binary on the bundle directory.
#[must_use]
pub fn pluginval_arguments(plugin: &Path) -> Vec<String> {
    vec![
        "--strictness-level".to_owned(),
        validator_pins().strictness.to_string(),
        "--timeout-ms".to_owned(),
        "120000".to_owned(),
        "--validate".to_owned(),
        plugin.display().to_string(),
    ]
}

/// Steinberg's validator, pointed at the VST3 bundle directory.
#[must_use]
pub fn steinberg_validator_arguments(plugin: &Path, validator: &Path) -> Vec<String> {
    vec![
        validator.display().to_string(),
        plugin.display().to_string(),
    ]
}

/// Accept Steinberg's validator when every test passed.
///
/// # Errors
///
/// Returns an error when the process failed or the summary is not zero
/// failures.
pub fn require_steinberg_validator_report(output: &str, success: bool) -> Result<(), String> {
    if !success || !output.contains(", 0 tests failed") {
        return Err("Steinberg's validator failed".to_owned());
    }
    Ok(())
}

/// Download the released validators if needed, then run them.
///
/// # Errors
///
/// Returns an error when a bundle is missing, a validator fails, or the
/// VST3 SDK would have to be downloaded again.
pub fn validate_workspace(root: &Path, release: bool) -> Result<(), String> {
    let profile = if release { "release" } else { "debug" };
    let clap = root.join("target").join(profile).join(FILE_CLAP);
    if !clap.is_file() {
        return Err(format!(
            "CLAP bundle not found at {}. Run bundle first.",
            clap.display()
        ));
    }
    let vst3_name = FILE_VST3;
    let vst3 = find_vst3(root, vst3_name)?;
    let tools = ensure_tools(root)?;
    let steinberg = ensure_steinberg_validator(root)?;
    let clap_dir = clap.parent().unwrap_or(Path::new("."));
    let steinberg_args = steinberg_validator_arguments(&vst3, &steinberg);
    let steinberg_output = run_tool(
        Path::new(&steinberg_args[0]),
        &steinberg_args[1..],
        Some(clap_dir),
        false,
    )?;
    let steinberg_text = text_of(&steinberg_output);
    require_steinberg_validator_report(&steinberg_text, steinberg_output.status.success())
        .map_err(|error| format!("{error}\n{}", tail(&steinberg_text)))?;
    println!("Steinberg's validator passed");

    let clap_output = run_tool(
        &tools.clap_validator,
        &["validate".to_owned(), clap.display().to_string()],
        Some(clap_dir),
        false,
    )?;
    let clap_text = text_of(&clap_output);
    if !clap_output.status.success() {
        return Err(format!(
            "clap-validator exited {}\n{}",
            clap_output.status,
            tail(&clap_text)
        ));
    }
    require_clap_validator_report(&clap_text)?;
    println!("{clap_text}");

    let pluginval_output = run_tool(
        &tools.pluginval,
        &pluginval_arguments(&vst3),
        Some(clap_dir),
        true,
    )?;
    let pluginval_text = text_of(&pluginval_output);
    require_pluginval_report(&pluginval_text, pluginval_output.status.success())
        .map_err(|error| format!("{error}\n{}", tail(&pluginval_text)))?;
    println!("pluginval passed, including the editor whilst processing");
    Ok(())
}

struct Tools {
    clap_validator: PathBuf,
    pluginval: PathBuf,
}

fn ensure_tools(root: &Path) -> Result<Tools, String> {
    let dir = root.join(".ci-tools").join("validators");
    fs::create_dir_all(&dir).map_err(|error| format!("creating {}: {error}", dir.display()))?;
    let pins = validator_pins();
    let clap_validator = dir.join(format!("clap-validator-{}", pins.clap_validator));
    if !clap_validator.is_file() {
        let archive = dir.join("clap-validator.tar.gz");
        download(pins.clap_validator_archive, &archive)?;
        let extracted = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive)
            .arg("-C")
            .arg(&dir)
            .status()
            .map_err(|error| format!("extracting clap-validator: {error}"))?;
        if !extracted.success() {
            return Err("extracting clap-validator failed".to_owned());
        }
        let unpacked = dir.join("clap-validator");
        fs::rename(&unpacked, &clap_validator).map_err(|error| {
            format!(
                "moving {} to {}: {error}",
                unpacked.display(),
                clap_validator.display()
            )
        })?;
        make_executable(&clap_validator)?;
    }
    expect_version(&clap_validator, &["--version"], pins.clap_validator)?;

    let pluginval = dir.join(format!("pluginval-{}", pins.pluginval));
    if !pluginval.is_file() {
        let archive = dir.join("pluginval.zip");
        download(pins.pluginval_archive, &archive)?;
        let extracted = Command::new("unzip")
            .args(["-q", "-o"])
            .arg(&archive)
            .arg("-d")
            .arg(&dir)
            .status()
            .map_err(|error| format!("extracting pluginval: {error}"))?;
        if !extracted.success() {
            return Err("extracting pluginval failed".to_owned());
        }
        let unpacked = dir.join("pluginval");
        fs::rename(&unpacked, &pluginval).map_err(|error| format!("moving pluginval: {error}"))?;
        make_executable(&pluginval)?;
    }
    expect_version(&pluginval, &["--version"], pins.pluginval)?;
    Ok(Tools {
        clap_validator,
        pluginval,
    })
}

fn download(url: &str, destination: &Path) -> Result<(), String> {
    let status = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-o"])
        .arg(destination)
        .arg(url)
        .status()
        .map_err(|error| format!("downloading {url}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("downloading {url} failed ({status})"))
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    let status = Command::new("chmod")
        .args(["+x"])
        .arg(path)
        .status()
        .map_err(|error| format!("chmod {}: {error}", path.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("chmod {} failed", path.display()))
    }
}

fn expect_version(binary: &Path, args: &[&str], version: &str) -> Result<(), String> {
    let output = Command::new(binary)
        .args(args)
        .output()
        .map_err(|error| format!("running {}: {error}", binary.display()))?;
    let text = text_of(&output);
    if text.contains(version) {
        Ok(())
    } else {
        Err(format!(
            "{} did not report {version}: {}",
            binary.display(),
            text.lines().next().unwrap_or("")
        ))
    }
}

fn ensure_steinberg_validator(root: &Path) -> Result<PathBuf, String> {
    let build = root.join("target").join("clap-wrapper");
    if let Some(found) = find_validator(&build.join("validator-build")) {
        return Ok(found);
    }
    let sdk = build.join("cpm").join("vst3sdk").join("CMakeLists.txt");
    if !sdk.is_file() {
        return Err(
            "the wrapper build has no VST3 SDK. Run wrap first; validate does not download it."
                .to_owned(),
        );
    }
    let validator_dir = build.join("validator-build");
    if validator_dir.is_dir() {
        fs::remove_dir_all(&validator_dir)
            .map_err(|error| format!("clearing {}: {error}", validator_dir.display()))?;
    }
    // The released target configures with whatever `c++` is. Point that
    // configure at g++, the same compiler the wrapper itself uses.
    let status = Command::new("cmake")
        .env("CC", "gcc")
        .env("CXX", "g++")
        .args([
            "--build",
            &build.display().to_string(),
            "--target",
            "vst3_validator",
        ])
        .status()
        .map_err(|error| format!("building the VST3 validator: {error}"))?;
    if !status.success() {
        return Err(
            "building Steinberg's validator from the already fetched SDK failed".to_owned(),
        );
    }
    find_validator(&build.join("validator-build"))
        .ok_or_else(|| "the wrapper SDK built, but no validator binary was found".to_owned())
}

fn find_validator(dir: &Path) -> Option<PathBuf> {
    let mut found = None;
    let _ = walk_files(dir, &mut |path| {
        if path.file_name().and_then(|name| name.to_str()) == Some("validator") && path.is_file() {
            found = Some(path.to_path_buf());
        }
    });
    found
}

fn walk_files(dir: &Path, visit: &mut impl FnMut(&Path)) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("reading {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("reading {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, visit)?;
        } else {
            visit(&path);
        }
    }
    Ok(())
}

fn walk_dirs(dir: &Path, name: &str, found: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.is_dir() || dir.file_name().and_then(|file| file.to_str()) == Some("_deps") {
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("reading {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("reading {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|file| file.to_str()) == Some(name) {
                found.push(path.clone());
            }
            walk_dirs(&path, name, found)?;
        }
    }
    Ok(())
}

fn find_vst3(root: &Path, name: &str) -> Result<PathBuf, String> {
    let build = root.join("target").join("clap-wrapper");
    let mut found = Vec::new();
    walk_dirs(&build, name, &mut found)?;
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no {name} under {}", build.display())),
        several => Err(format!("more than one {name}: {several:?}")),
    }
}

fn run_tool(
    binary: &Path,
    args: &[String],
    clap_dir: Option<&Path>,
    needs_display: bool,
) -> Result<Output, String> {
    let mut command =
        if needs_display && std::env::var_os("DISPLAY").is_none_or(|value| value.is_empty()) {
            let mut command = Command::new("xvfb-run");
            command.arg("-a");
            command.arg(binary);
            command
        } else {
            Command::new(binary)
        };
    command.args(args);
    if let Some(clap_dir) = clap_dir {
        command.env("CLAP_PATH", clap_dir);
    }
    if let Some(icd) = lavapipe_icd() {
        command.env("VK_DRIVER_FILES", &icd);
        command.env("VK_ICD_FILENAMES", &icd);
    }
    command
        .output()
        .map_err(|error| format!("running {}: {error}", binary.display()))
}

fn lavapipe_icd() -> Option<PathBuf> {
    for candidate in [
        "/usr/share/vulkan/icd.d/lvp_icd.x86_64.json",
        "/usr/share/vulkan/icd.d/lvp_icd.json",
    ] {
        let path = PathBuf::from(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn text_of(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn tail(text: &str) -> String {
    let max = 6_000;
    if text.len() <= max {
        text.to_owned()
    } else {
        text[text.len() - max..].to_owned()
    }
}
