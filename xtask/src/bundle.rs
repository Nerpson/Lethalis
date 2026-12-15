// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copy the built cdylib to the CLAP file name from ADR-0003.
//!
//! Linux and Windows ship one file named [`FILE_CLAP`](lethalis_plugin::identity::FILE_CLAP).
//! macOS ships a bundle directory of that name. Its `Info.plist` identifier
//! is [`BUNDLE_ID_CLAP`](lethalis_plugin::identity::BUNDLE_ID_CLAP). This
//! command does not call Cargo.

use std::fs;
use std::path::{Path, PathBuf};

use lethalis_plugin::identity::{BUNDLE_ID_CLAP, FILE_CLAP, PRODUCT_NAME};

/// Text compiled into the editor glue. A cdylib without it has no GUI.
const EDITOR_MARKER: &str = "the editor is an embedded native window";

/// Copy `cdylib` to `output_dir` under the frozen CLAP file name.
///
/// The destination file name is checked after the copy. A name other than
/// [`FILE_CLAP`](lethalis_plugin::identity::FILE_CLAP) is an error.
///
/// # Errors
///
/// Returns an error when `cdylib` is missing, the copy fails, or the
/// written name is not the CLAP file name.
pub fn install_clap(cdylib: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    if !cdylib.is_file() {
        return Err(format!("cdylib not found: {}", cdylib.display()));
    }
    fs::create_dir_all(output_dir).map_err(|error| error.to_string())?;
    let destination = output_dir.join(FILE_CLAP);
    fs::copy(cdylib, &destination).map_err(|error| format!("copying the cdylib: {error}"))?;
    require_clap_file_name(&destination)?;
    if !destination.is_file() {
        return Err(format!("{} is not a file", destination.display()));
    }
    Ok(destination)
}

/// Fail unless `path`'s file name is the frozen CLAP name.
///
/// # Errors
///
/// Returns an error naming both the actual file name and the expected one.
pub fn require_clap_file_name(path: &Path) -> Result<(), String> {
    let actual = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if actual != FILE_CLAP {
        return Err(format!(
            "output file name is {actual}, expected {FILE_CLAP}"
        ));
    }
    Ok(())
}

/// macOS `Info.plist` for the CLAP bundle.
///
/// The identifier is the frozen bundle id. Linux and Windows do not have a
/// bundle id; they copy the library and do not write this file.
#[must_use]
pub fn macos_info_plist() -> String {
    let version = env!("CARGO_PKG_VERSION");
    format!(
        "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
\t<key>CFBundleExecutable</key>
\t<string>{PRODUCT_NAME}</string>
\t<key>CFBundleIdentifier</key>
\t<string>{BUNDLE_ID_CLAP}</string>
\t<key>CFBundleName</key>
\t<string>{PRODUCT_NAME}</string>
\t<key>CFBundlePackageType</key>
\t<string>BNDL</string>
\t<key>CFBundleShortVersionString</key>
\t<string>{version}</string>
\t<key>CFBundleVersion</key>
\t<string>{version}</string>
</dict>
</plist>
"
    )
}

/// Write the macOS `.clap` bundle next to where a host scans a directory.
///
/// # Errors
///
/// Returns an error when the directory cannot be created, the plist cannot
/// be written, or the bundle directory name is not the CLAP file name.
pub fn install_macos_bundle(cdylib: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    if !cdylib.is_file() {
        return Err(format!("cdylib not found: {}", cdylib.display()));
    }
    let destination = output_dir.join(FILE_CLAP);
    let macos = destination.join("Contents").join("MacOS");
    fs::create_dir_all(&macos).map_err(|error| error.to_string())?;
    fs::write(
        destination.join("Contents").join("Info.plist"),
        macos_info_plist(),
    )
    .map_err(|error| format!("writing Info.plist: {error}"))?;
    fs::copy(cdylib, macos.join(PRODUCT_NAME))
        .map_err(|error| format!("copying the executable: {error}"))?;
    require_clap_file_name(&destination)?;
    Ok(destination)
}

pub(crate) fn bundle_workspace(root: &Path, release: bool) -> Result<PathBuf, String> {
    let profile = if release { "release" } else { "debug" };
    let dir = target_dir(root).join(profile);
    let cdylib = dir.join(cdylib_file_name());
    if !cdylib.is_file() {
        return Err(format!(
            "cdylib not found at {}. Build lethalis-plugin first; bundle does not run Cargo.",
            cdylib.display()
        ));
    }
    let written = if cfg!(target_os = "macos") {
        install_macos_bundle(&cdylib, &dir)?
    } else {
        install_clap(&cdylib, &dir)?
    };
    require_editor(&written)?;
    Ok(written)
}

/// Fail unless the built plugin contains the editor glue.
///
/// # Errors
///
/// Returns an error when the cdylib, or the macOS executable inside the
/// bundle, does not contain [`EDITOR_MARKER`].
pub(crate) fn require_editor(bundle: &Path) -> Result<(), String> {
    let bytes = editor_bytes(bundle)?;
    require_editor_bytes(&bytes)
}

fn editor_bytes(bundle: &Path) -> Result<Vec<u8>, String> {
    let path = if bundle.is_dir() {
        bundle.join("Contents").join("MacOS").join(PRODUCT_NAME)
    } else {
        bundle.to_path_buf()
    };
    fs::read(&path).map_err(|error| format!("reading {}: {error}", path.display()))
}

pub(crate) fn require_editor_bytes(bytes: &[u8]) -> Result<(), String> {
    let marker = EDITOR_MARKER.as_bytes();
    if bytes.windows(marker.len()).any(|window| window == marker) {
        Ok(())
    } else {
        Err(format!(
            "the bundle was built without the editor ({EDITOR_MARKER})"
        ))
    }
}

fn target_dir(root: &Path) -> PathBuf {
    env_target_dir().unwrap_or_else(|| root.join("target"))
}

fn env_target_dir() -> Option<PathBuf> {
    let value = std::env::var_os("CARGO_TARGET_DIR")?;
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn cdylib_file_name() -> &'static str {
    if cfg!(windows) {
        "lethalis_plugin.dll"
    } else if cfg!(target_os = "macos") {
        "liblethalis_plugin.dylib"
    } else {
        "liblethalis_plugin.so"
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use lethalis_plugin::identity::{BUNDLE_ID_CLAP, FILE_CLAP, PRODUCT_NAME};

    use super::{install_clap, install_macos_bundle, macos_info_plist, require_clap_file_name};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lethalis-bundle-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{error}"));
        dir
    }

    #[test]
    fn linux_cdylib_is_copied_to_lethalis_clap() {
        let dir = scratch("linux");
        let cdylib = dir.join("liblethalis_plugin.so");
        fs::write(&cdylib, b"cdylib-bytes").unwrap();
        let out = dir.join("out");
        fs::create_dir(&out).unwrap();

        let written = install_clap(&cdylib, &out).expect("bundle");
        assert_eq!(written.file_name().unwrap(), "Lethalis.clap");
        assert_eq!(written.file_name().unwrap(), FILE_CLAP);
        assert!(
            written.is_file(),
            "Linux CLAP is the cdylib, not a directory"
        );
        assert_eq!(fs::read(&written).unwrap(), b"cdylib-bytes");

        let rejected = require_clap_file_name(PathBuf::from("liblethalis_plugin.so").as_path());
        assert!(
            rejected.is_err(),
            "the command must reject a different file name"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn macos_plist_uses_the_clap_bundle_id() {
        let plist = macos_info_plist();
        assert!(plist.contains(BUNDLE_ID_CLAP));
        assert!(plist.contains("CFBundleIdentifier"));
        assert!(plist.contains(PRODUCT_NAME));
    }

    #[test]
    fn macos_bundle_directory_uses_the_clap_name() {
        let dir = scratch("macos");
        let cdylib = dir.join("plugin.dylib");
        fs::write(&cdylib, b"mach-o").unwrap();
        let out = dir.join("out");
        fs::create_dir(&out).unwrap();
        let bundle = install_macos_bundle(&cdylib, &out).expect("macos bundle");
        assert_eq!(bundle.file_name().unwrap(), FILE_CLAP);
        assert!(bundle.is_dir());
        let plist = fs::read_to_string(bundle.join("Contents").join("Info.plist")).expect("plist");
        assert!(plist.contains(BUNDLE_ID_CLAP));
        let executable =
            fs::read(bundle.join("Contents").join("MacOS").join(PRODUCT_NAME)).expect("executable");
        assert_eq!(executable, b"mach-o");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_without_the_editor_is_refused() {
        let error = super::require_editor_bytes(b"cdylib-bytes").expect_err("no editor");
        assert!(error.contains("editor"));
    }

    #[test]
    fn a_library_with_the_editor_marker_is_accepted() {
        let mut bytes = b"prefix ".to_vec();
        bytes.extend(super::EDITOR_MARKER.as_bytes());
        super::require_editor_bytes(&bytes).expect("editor linked");
    }
}
