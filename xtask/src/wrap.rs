// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Project the built CLAP to VST3 and a standalone app.
//!
//! clap-wrapper is fetched by its release tag and compiled from that tree.
//! Nothing in this module edits the clone. The announced VST3 class id is
//! the processor id from [`identity`](lethalis_plugin::identity). The edit
//! controller id stays reserved there and is not passed to the build.
//!
//! This does not call Cargo. Build `lethalis-plugin` and run `bundle`
//! first. Audio Unit and Windows toolchains are not configured here.
//!
//! # Real-time safety
//!
//! None of this runs on the audio thread. It is a configure, a compile,
//! and a short process start.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use lethalis_plugin::identity::{
    BUNDLE_ID_APP, BUNDLE_ID_VST3, FILE_CLAP, FILE_STANDALONE, FILE_VST3, PRODUCT_NAME,
    VST3_CONTROLLER_UUID, VST3_PROCESSOR_UUID,
};

/// Where the unmodified wrapper comes from.
pub struct WrapperPin {
    /// Git tag the build fetches.
    pub git_tag: &'static str,
    /// Commit that tag names. A moved tag fails the build.
    pub commit: &'static str,
    /// Repository URL. Not a fork.
    pub repository: &'static str,
}

/// How this repository asks clap-wrapper to project the CLAP.
///
/// The flags are independent acceptance switches, so they stay separate
/// booleans.
#[allow(clippy::struct_excessive_bools)]
pub struct Projection {
    /// Standalone executable name, and the macOS app name.
    pub product_name: &'static str,
    /// VST3 bundle directory name.
    pub vst3_file_name: &'static str,
    /// macOS standalone bundle directory name.
    pub standalone_file_name: &'static str,
    /// The one class id the factory announces.
    pub processor_uuid: &'static str,
    /// macOS bundle id of the VST3.
    pub vst3_bundle_id: &'static str,
    /// macOS bundle id of the standalone app.
    pub app_bundle_id: &'static str,
    /// Windows VST3 is a folder bundle.
    pub windows_folder_vst3: bool,
    /// The released single-file switch stays off.
    pub windows_single_file: bool,
    /// Architecture folders this milestone ships on Windows.
    pub windows_folders: &'static [&'static str],
    /// The wrapper must not forward every note expression.
    pub forwards_note_expressions: bool,
    /// `AUv2` is a later build.
    pub builds_auv2: bool,
}

/// The clap-wrapper release this build fetches.
#[must_use]
pub fn wrapper_pin() -> WrapperPin {
    WrapperPin {
        git_tag: "v0.18.0",
        commit: "c3a2531a5e66572b4246fc64271e2103d0de37bb",
        repository: "https://github.com/free-audio/clap-wrapper.git",
    }
}

/// Identifiers and switches passed to the wrapper.
///
/// The Windows folders are the two this milestone ships. A 32-bit folder
/// and an `arm64ec` folder are not in the list.
#[must_use]
pub fn projection() -> Projection {
    Projection {
        product_name: PRODUCT_NAME,
        vst3_file_name: FILE_VST3,
        standalone_file_name: FILE_STANDALONE,
        processor_uuid: VST3_PROCESSOR_UUID,
        vst3_bundle_id: BUNDLE_ID_VST3,
        app_bundle_id: BUNDLE_ID_APP,
        windows_folder_vst3: true,
        windows_single_file: false,
        windows_folders: &["x86_64-win", "arm64-win"],
        forwards_note_expressions: false,
        builds_auv2: false,
    }
}

/// Configure, build, and check the VST3 and the standalone.
///
/// # Errors
///
/// Returns an error when the CLAP bundle is missing, the wrapper tag is not
/// the pinned commit, the clone is dirty, the VST3 does not announce the
/// processor id, or the standalone does not stay up.
pub fn project_workspace(root: &Path, release: bool) -> Result<Projected, String> {
    let clap = clap_bundle(root, release)?;
    let build = root.join("target").join(if release {
        "clap-wrapper-release"
    } else {
        "clap-wrapper"
    });
    configure(root, &build)?;
    require_unmodified_clone(&build)?;
    build_wrapper(&build)?;
    let vst3 = find_named(&build, FILE_VST3, true)?;
    let library = vst3_library(&vst3)?;
    require_announced_processor(
        &fs::read(&library).map_err(|error| format!("reading {}: {error}", library.display()))?,
    )?;
    let standalone = find_named(&build, PRODUCT_NAME, false)?;
    prove_standalone_starts(&standalone, clap.parent().unwrap_or(Path::new(".")))?;
    Ok(Projected { vst3, standalone })
}

/// Paths the projection wrote.
pub struct Projected {
    /// `Lethalis.vst3` directory.
    pub vst3: PathBuf,
    /// Standalone executable.
    pub standalone: PathBuf,
}

fn clap_bundle(root: &Path, release: bool) -> Result<PathBuf, String> {
    let profile = if release { "release" } else { "debug" };
    let path = root.join("target").join(profile).join(FILE_CLAP);
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "CLAP bundle not found at {}. Build lethalis-plugin and run bundle first.",
            path.display()
        ))
    }
}

fn configure(root: &Path, build: &Path) -> Result<(), String> {
    require_cmake_version()?;
    let projection = projection();
    let source = root.join("wrappers").join("clap-wrapper");
    let mut args = vec![
        "-S".to_owned(),
        source.display().to_string(),
        "-B".to_owned(),
        build.display().to_string(),
        "-DCMAKE_BUILD_TYPE=Release".to_owned(),
        // The image's default `c++` can be Clang without a libstdc++ link.
        // The CI package is g++, so the projection uses that compiler.
        "-DCMAKE_C_COMPILER=gcc".to_owned(),
        "-DCMAKE_CXX_COMPILER=g++".to_owned(),
    ];
    args.push(define("LETHALIS_PRODUCT_NAME", projection.product_name));
    args.push(define(
        "LETHALIS_VST3_PROCESSOR_UUID",
        projection.processor_uuid,
    ));
    args.push(define("LETHALIS_VST3_BUNDLE_ID", projection.vst3_bundle_id));
    args.push(define("LETHALIS_APP_BUNDLE_ID", projection.app_bundle_id));
    run("cmake", &args, None)
}

pub(crate) fn cmake_version_supports_the_wrapper(version_line: &str) -> bool {
    let Some(rest) = version_line
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("cmake version "))
    else {
        return false;
    };
    let mut parts = rest.split(['.', '-']);
    let major: u32 = parts.next().unwrap_or("0").parse().unwrap_or(0);
    let minor: u32 = parts.next().unwrap_or("0").parse().unwrap_or(0);
    major > 3 || (major == 3 && minor >= 27)
}

fn require_cmake_version() -> Result<(), String> {
    let output = Command::new("cmake")
        .arg("--version")
        .output()
        .map_err(|error| format!("cmake is not on PATH: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    if cmake_version_supports_the_wrapper(&text) {
        Ok(())
    } else {
        Err(format!(
            "clap-wrapper 0.18.0 needs CMake 3.27 or newer (it sets CMP0149); found {}",
            text.lines().next().unwrap_or("no version")
        ))
    }
}

fn define(name: &str, value: &str) -> String {
    format!("-D{name}={value}")
}

fn build_wrapper(build: &Path) -> Result<(), String> {
    run(
        "cmake",
        &[
            "--build".to_owned(),
            build.display().to_string(),
            "--parallel".to_owned(),
        ],
        None,
    )
}

fn require_unmodified_clone(build: &Path) -> Result<(), String> {
    let source = build.join("_deps").join("clap-wrapper-src");
    if !source.join("CMakeLists.txt").is_file() {
        return Err(format!(
            "clap-wrapper was not fetched at {}",
            source.display()
        ));
    }
    let pin = wrapper_pin();
    let head = git(&source, &["rev-parse", "HEAD"])?;
    if head != pin.commit {
        return Err(format!(
            "clap-wrapper HEAD is {head}, expected {} ({})",
            pin.commit, pin.git_tag
        ));
    }
    let status = git(&source, &["status", "--porcelain"])?;
    if !status.is_empty() {
        return Err(format!("clap-wrapper tree is modified:\n{status}"));
    }
    git_ok(&source, &["diff", "--exit-code"])?;
    let listed = fs::read_to_string(source.join("CMakeLists.txt"))
        .map_err(|error| format!("reading wrapper CMakeLists.txt: {error}"))?;
    if !listed.contains("VERSION 0.18.0") {
        return Err("fetched clap-wrapper does not declare version 0.18.0".to_owned());
    }
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = git_output(dir, args)?;
    if !output.status.success() {
        return Err(git_failure(dir, args, &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn git_ok(dir: &Path, args: &[&str]) -> Result<(), String> {
    let output = git_output(dir, args)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(git_failure(dir, args, &output))
    }
}

fn git_output(dir: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| {
            format!(
                "running git {} in {}: {error}",
                args.join(" "),
                dir.display()
            )
        })
}

fn git_failure(dir: &Path, args: &[&str], output: &Output) -> String {
    format!(
        "git {} in {} failed ({}): {}",
        args.join(" "),
        dir.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

fn find_named(build: &Path, name: &str, directory: bool) -> Result<PathBuf, String> {
    let mut found = Vec::new();
    walk(build, &mut |path| {
        if path.file_name().and_then(|file| file.to_str()) != Some(name) {
            return;
        }
        if directory == path.is_dir() {
            found.push(path.to_path_buf());
        }
    })?;
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no {name} under {}", build.display())),
        several => Err(format!(
            "more than one {name} under {}: {}",
            build.display(),
            several
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn walk(dir: &Path, visit: &mut impl FnMut(&Path)) -> Result<(), String> {
    if dir.file_name().and_then(|name| name.to_str()) == Some("_deps") {
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("reading {}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("reading {}: {error}", dir.display()))?;
        let path = entry.path();
        visit(&path);
        if path.is_dir() {
            walk(&path, visit)?;
        }
    }
    Ok(())
}

fn vst3_library(bundle: &Path) -> Result<PathBuf, String> {
    let contents = bundle.join("Contents");
    let entries = fs::read_dir(&contents)
        .map_err(|error| format!("reading {}: {error}", contents.display()))?;
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("reading {}: {error}", contents.display()))?;
        let path = entry.path();
        if path.is_dir() {
            folders.push(path);
        }
    }
    if folders.len() != 1 {
        return Err(format!(
            "{} has {} architecture folders; a Linux build has one",
            contents.display(),
            folders.len()
        ));
    }
    let folder = &folders[0];
    let name = folder
        .file_name()
        .and_then(|file| file.to_str())
        .unwrap_or("");
    if !name.ends_with("-linux") {
        return Err(format!(
            "Linux VST3 folder is {name}; expected a -linux folder"
        ));
    }
    if name.contains("arm64ec") || name == "x86-win" {
        return Err(format!("VST3 folder {name} is outside this milestone"));
    }
    let library = folder.join(format!("{PRODUCT_NAME}.so"));
    if library.is_file() {
        Ok(library)
    } else {
        Err(format!("VST3 library not found at {}", library.display()))
    }
}

pub(crate) fn require_announced_processor(bytes: &[u8]) -> Result<(), String> {
    let processor = VST3_PROCESSOR_UUID.as_bytes();
    let controller = VST3_CONTROLLER_UUID.as_bytes();
    if !contains_bytes(bytes, processor) {
        return Err(format!(
            "the VST3 does not announce the processor id {VST3_PROCESSOR_UUID}"
        ));
    }
    if contains_bytes(bytes, controller) {
        return Err(format!(
            "the VST3 announces the reserved edit controller id {VST3_CONTROLLER_UUID}"
        ));
    }
    // `kVstAudioEffectClass` in the VST3 SDK. The unmodified wrapper
    // registers that one class.
    if !contains_bytes(bytes, b"Audio Module Class") {
        return Err("the VST3 does not register the audio effect class".to_owned());
    }
    Ok(())
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn prove_standalone_starts(binary: &Path, clap_dir: &Path) -> Result<(), String> {
    let limit = Duration::from_secs(20);
    let mut command = standalone_command(limit);
    command.arg(binary).env("CLAP_PATH", clap_dir);
    let output = command
        .output()
        .map_err(|error| format!("starting {}: {error}", binary.display()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let code = output.status.code();
    // `timeout` returns 124 when the process is still running, and 137
    // after it follows the terminate with a kill.
    let stayed_up = code == Some(124) || code == Some(137);
    let finished_without_audio = output.status.success()
        && (text.contains("No audio input or output device is available")
            || text.contains("No audio device"));
    if text.contains("No Entry") || text.contains("XOpenDisplay failed") {
        return Err(format!(
            "standalone did not open the CLAP (status {}):\n{}",
            output.status,
            tail(&text)
        ));
    }
    if stayed_up || finished_without_audio {
        return Ok(());
    }
    Err(format!(
        "standalone exited {} before it was running:\n{}",
        output.status,
        tail(&text)
    ))
}

fn standalone_command(limit: Duration) -> Command {
    let seconds = limit.as_secs().to_string();
    let display = std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());
    let mut command = if display {
        Command::new("timeout")
    } else {
        let mut command = Command::new("xvfb-run");
        command.arg("-a");
        command.arg("timeout");
        command
    };
    command.arg("--kill-after=2s");
    command.arg(seconds);
    command
}

fn tail(text: &str) -> String {
    let max = 4_000;
    if text.len() <= max {
        text.to_owned()
    } else {
        text[text.len() - max..].to_owned()
    }
}

fn run(program: &str, args: &[String], dir: Option<&Path>) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(args);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let output = command
        .output()
        .map_err(|error| format!("running {program}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        Err(format!(
            "{program} failed ({})\n{}",
            output.status,
            tail(&text)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{projection, require_announced_processor};

    #[test]
    fn a_library_without_the_processor_id_is_refused() {
        let error = require_announced_processor(b"not a plugin").expect_err("missing id");
        assert!(error.contains("processor"));
    }

    #[test]
    fn a_library_that_also_names_the_controller_is_refused() {
        let projection = projection();
        let mut bytes = projection.processor_uuid.as_bytes().to_vec();
        bytes.extend(lethalis_plugin::identity::VST3_CONTROLLER_UUID.as_bytes());
        let error = require_announced_processor(&bytes).expect_err("controller announced");
        assert!(error.contains("controller"));
    }

    #[test]
    fn cmake_3_25_cannot_read_the_released_lists() {
        assert!(!super::cmake_version_supports_the_wrapper(
            "cmake version 3.25.1"
        ));
        assert!(super::cmake_version_supports_the_wrapper(
            "cmake version 3.27.0"
        ));
        assert!(super::cmake_version_supports_the_wrapper(
            "cmake version 3.28.3"
        ));
    }

    #[test]
    fn a_library_with_only_the_processor_id_is_accepted() {
        let projection = projection();
        let mut bytes = projection.processor_uuid.as_bytes().to_vec();
        bytes.extend(b"Audio Module Class");
        require_announced_processor(&bytes).expect("processor only");
    }
}
