// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross-compile the Windows x64 `VST3` folder bundle from Linux.
//!
//! The `CLAP` cdylib is built first, with `cargo-xwin`. This module then
//! configures the unmodified clap-wrapper with the `CMake` toolchain that
//! cargo-xwin wrote, and checks the module Linux can check: a PE x64 DLL,
//! the `GetPluginFactory` export, the processor id, and the absence of the
//! edit controller id. Native ARM64 and a native Windows runner are not
//! part of this build.
//!
//! This does not call Cargo.
//!
//! # Real-time safety
//!
//! None of this runs on the audio thread.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lethalis_plugin::identity::{FILE_CLAP, FILE_VST3, VST3_CONTROLLER_UUID, VST3_PROCESSOR_UUID};

use crate::pe::{self, PeModule};
use crate::wrap::projection;

/// Where the Windows x64 bundle puts the module.
pub struct WindowsX64Vst3Layout {
    /// `Contents` folder for this architecture.
    pub arch_folder: &'static str,
    /// Module file name inside that folder.
    pub module_file: &'static str,
    /// CLAP file the wrapper loads from a CLAP search path.
    pub clap_file: &'static str,
}

/// The only Windows folder this build produces.
#[must_use]
pub fn windows_x64_vst3_layout() -> WindowsX64Vst3Layout {
    WindowsX64Vst3Layout {
        arch_folder: "x86_64-win",
        module_file: FILE_VST3,
        clap_file: FILE_CLAP,
    }
}

/// Read a PE image.
///
/// # Errors
///
/// Returns an error when `bytes` is not a PE32+ image.
pub fn inspect_pe(bytes: &[u8]) -> Result<PeModule, String> {
    pe::inspect_pe(bytes)
}

/// The checks Linux can make on the Windows module.
///
/// # Errors
///
/// Returns an error when the image is not a PE x64 DLL, does not export
/// `GetPluginFactory`, lacks the processor id, or contains the edit
/// controller id.
pub fn require_windows_vst3_module(bytes: &[u8]) -> Result<(), String> {
    let module = inspect_pe(bytes)?;
    if !module.is_x64_dll() {
        return Err("the VST3 module is not a PE x64 DLL".to_owned());
    }
    if !module.exports_name("GetPluginFactory") {
        return Err("the VST3 module does not export GetPluginFactory".to_owned());
    }
    if !contains(bytes, VST3_PROCESSOR_UUID.as_bytes()) {
        return Err(format!(
            "the VST3 does not announce the processor id {VST3_PROCESSOR_UUID}"
        ));
    }
    if contains(bytes, VST3_CONTROLLER_UUID.as_bytes()) {
        return Err(format!(
            "the VST3 announces the reserved edit controller id {VST3_CONTROLLER_UUID}"
        ));
    }
    Ok(())
}

/// Configure the wrapper for Windows x64 and stage the bundle.
///
/// The cdylib `target/x86_64-pc-windows-msvc/release/lethalis_plugin.dll`
/// and `cargo-xwin`'s `CMake` toolchain must already exist. `XWIN_CACHE_DIR`
/// selects that cache. The staged tree is `dist/windows-x64`.
///
/// # Errors
///
/// Returns an error when the toolchain, the cdylib, or the built module is
/// missing, or when the module fails [`require_windows_vst3_module`].
pub fn project_windows(root: &Path) -> Result<PathBuf, String> {
    let dll = root
        .join("target")
        .join("x86_64-pc-windows-msvc")
        .join("release")
        .join("lethalis_plugin.dll");
    if !dll.is_file() {
        return Err(format!(
            "Windows cdylib not found at {}. Build it with cargo-xwin first.",
            dll.display()
        ));
    }
    require_clap_dll(
        &fs::read(&dll).map_err(|error| format!("reading {}: {error}", dll.display()))?,
    )?;
    let build = root.join("target").join("clap-wrapper-windows");
    configure_windows(root, &build)?;
    build_windows(&build)?;
    let module = find_module(&build)?;
    let bytes =
        fs::read(&module).map_err(|error| format!("reading {}: {error}", module.display()))?;
    require_windows_vst3_module(&bytes)?;
    stage(root, &module, &dll)
}

fn require_clap_dll(bytes: &[u8]) -> Result<(), String> {
    let module = inspect_pe(bytes)?;
    if !module.is_x64_dll() {
        return Err("the Windows CLAP is not a PE x64 DLL".to_owned());
    }
    if !module.exports_name("clap_entry") {
        return Err("the Windows CLAP does not export clap_entry".to_owned());
    }
    if contains(bytes, b"the editor is an embedded native window") {
        Ok(())
    } else {
        Err("the Windows CLAP was built without the editor".to_owned())
    }
}

fn configure_windows(root: &Path, build: &Path) -> Result<(), String> {
    let toolchain = toolchain_file()?;
    let projection = projection();
    let source = root.join("wrappers").join("clap-wrapper");
    let args = vec![
        "-S".to_owned(),
        source.display().to_string(),
        "-B".to_owned(),
        build.display().to_string(),
        "-G".to_owned(),
        "Ninja".to_owned(),
        "-DCMAKE_BUILD_TYPE=Release".to_owned(),
        format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain.display()),
        "-DLETHALIS_BUILD_STANDALONE=OFF".to_owned(),
        define("LETHALIS_PRODUCT_NAME", projection.product_name),
        define("LETHALIS_VST3_PROCESSOR_UUID", projection.processor_uuid),
        define("LETHALIS_VST3_BUNDLE_ID", projection.vst3_bundle_id),
        define("LETHALIS_APP_BUNDLE_ID", projection.app_bundle_id),
    ];
    run("cmake", &args)
}

fn define(name: &str, value: &str) -> String {
    format!("-D{name}={value}")
}

fn toolchain_file() -> Result<PathBuf, String> {
    let base = xwin_cache_dir();
    let path = base
        .join("cmake")
        .join("clang-cl")
        .join("x86_64-pc-windows-msvc-toolchain.cmake");
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "cargo-xwin toolchain not found at {}. Run cargo xwin build first.",
            path.display()
        ))
    }
}

fn xwin_cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XWIN_CACHE_DIR").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let cache =
        std::env::var_os("XDG_CACHE_HOME").map_or_else(|| home.join(".cache"), PathBuf::from);
    cache.join("cargo-xwin")
}

fn build_windows(build: &Path) -> Result<(), String> {
    run(
        "cmake",
        &[
            "--build".to_owned(),
            build.display().to_string(),
            "--parallel".to_owned(),
        ],
    )
}

fn find_module(build: &Path) -> Result<PathBuf, String> {
    let layout = windows_x64_vst3_layout();
    let mut found = Vec::new();
    walk(build, &mut |path| {
        if path.is_file() && path.ends_with(Path::new(layout.arch_folder).join(layout.module_file))
        {
            found.push(path.to_path_buf());
        }
        if let Some(name) = path.file_name().and_then(|name| name.to_str())
            && (name == "arm64-win" || name == "arm64ec-win" || name == "x86-win")
        {
            found.push(path.to_path_buf());
        }
    })?;
    let modules: Vec<_> = found
        .iter()
        .filter(|path| path.is_file())
        .cloned()
        .collect();
    if found.iter().any(|path| path.is_dir()) {
        return Err(
            "the Windows build produced an architecture folder outside x86_64-win".to_owned(),
        );
    }
    match modules.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!(
            "no {}/{} under {}",
            layout.arch_folder,
            layout.module_file,
            build.display()
        )),
        several => Err(format!("more than one Windows module: {several:?}")),
    }
}

fn stage(root: &Path, module: &Path, dll: &Path) -> Result<PathBuf, String> {
    let layout = windows_x64_vst3_layout();
    let dest = root.join("dist").join("windows-x64");
    let bundle = dest
        .join(FILE_VST3)
        .join("Contents")
        .join(layout.arch_folder);
    fs::create_dir_all(&bundle)
        .map_err(|error| format!("creating {}: {error}", bundle.display()))?;
    let staged_module = bundle.join(layout.module_file);
    fs::copy(module, &staged_module)
        .map_err(|error| format!("copying the VST3 module: {error}"))?;
    fs::copy(dll, dest.join(layout.clap_file))
        .map_err(|error| format!("copying the CLAP: {error}"))?;
    Ok(dest)
}

fn walk(dir: &Path, visit: &mut impl FnMut(&Path)) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    if dir.file_name().and_then(|name| name.to_str()) == Some("_deps") {
        return Ok(());
    }
    let entries =
        fs::read_dir(dir).map_err(|error| format!("reading {}: {error}", dir.display()))?;
    for entry in entries {
        let path = entry
            .map_err(|error| format!("reading {}: {error}", dir.display()))?
            .path();
        visit(&path);
        if path.is_dir() {
            walk(&path, visit)?;
        }
    }
    Ok(())
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

fn run(program: &str, args: &[String]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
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
        let max = 4_000usize;
        let tail = if text.len() <= max {
            text
        } else {
            text[text.len() - max..].to_owned()
        };
        Err(format!("{program} failed ({})\n{tail}", output.status))
    }
}
