// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Repository tasks for Lethalis.
//!
//! Run with `cargo xtask <command>`. Formatting, Clippy, the test suite,
//! cargo-deny and REUSE are invoked by `tools/ci-linux.sh`, which is also
//! what GitLab runs. Tasks that shell out to Cargo would deadlock under
//! `cargo run`, so those checks stay in the shell script. `bundle` only
//! copies a cdylib that is already built.

mod bundle;
mod graph;
mod pe;
mod validate;
mod windows;
mod wrap;

use std::env;
use std::path::PathBuf;

pub use bundle::{install_clap, macos_info_plist, require_clap_file_name};
pub use validate::{
    pluginval_arguments, require_clap_validator_report, require_pluginval_report,
    require_steinberg_validator_report, steinberg_validator_arguments, validator_pins,
};
pub use windows::{
    bundled_clap_relative, inspect_pe, project_windows, require_windows_vst3_module,
    stock_windows_dll, windows_x64_vst3_layout,
};
pub use wrap::{project_workspace, projection, wrapper_pin};

/// Run one xtask command.
///
/// `0` means success. `1` means the command ran and failed. `2` means the
/// arguments were not a known command.
pub fn run(args: impl Iterator<Item = String>) -> u8 {
    let args: Vec<String> = args.collect();
    match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h") => {
            print_help();
            0
        }
        Some("check-deps") if args.len() == 1 => match graph::check_workspace(&workspace_root()) {
            Ok(()) => {
                println!("dependency direction matches the workspace graph");
                0
            }
            Err(error) => {
                eprintln!("dependency direction check failed:\n{error}");
                1
            }
        },
        Some("check-deps") => {
            eprintln!("check-deps takes no arguments");
            2
        }
        Some("bundle") => bundle_command(&args[1..]),
        Some("wrap") => wrap_command(&args[1..]),
        Some("validate") => validate_command(&args[1..]),
        Some("wrap-windows") => wrap_windows_command(&args[1..]),
        Some(other) => {
            eprintln!("unknown command: {other}");
            print_help();
            2
        }
    }
}

fn bundle_command(args: &[String]) -> u8 {
    let release = match args {
        [] => false,
        [flag] if flag == "--release" => true,
        _ => {
            eprintln!("bundle accepts only --release");
            return 2;
        }
    };
    match bundle::bundle_workspace(&workspace_root(), release) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(error) => {
            eprintln!("bundle failed: {error}");
            1
        }
    }
}

fn wrap_command(args: &[String]) -> u8 {
    let release = match args {
        [] => false,
        [flag] if flag == "--release" => true,
        _ => {
            eprintln!("wrap accepts only --release");
            return 2;
        }
    };
    match wrap::project_workspace(&workspace_root(), release) {
        Ok(projected) => {
            println!("{}", projected.vst3.display());
            println!("{}", projected.standalone.display());
            0
        }
        Err(error) => {
            eprintln!("wrap failed: {error}");
            1
        }
    }
}

fn validate_command(args: &[String]) -> u8 {
    let release = match args {
        [] => false,
        [flag] if flag == "--release" => true,
        _ => {
            eprintln!("validate accepts only --release");
            return 2;
        }
    };
    match validate::validate_workspace(&workspace_root(), release) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("validate failed: {error}");
            1
        }
    }
}

fn wrap_windows_command(args: &[String]) -> u8 {
    if !args.is_empty() {
        eprintln!("wrap-windows takes no arguments");
        return 2;
    }
    match windows::project_windows(&workspace_root()) {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(error) => {
            eprintln!("wrap-windows failed: {error}");
            1
        }
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn print_help() {
    println!(
        "\
lethalis xtask

Usage: cargo xtask <command>

Commands:
  check-deps    Fail if a workspace crate depends on one the graph forbids
  bundle        Copy the built cdylib to Lethalis.clap
  wrap          Project that CLAP to Lethalis.vst3 and a standalone
  validate      Run clap-validator 0.3.2 and pluginval 1.0.4
  wrap-windows  Project the Windows x64 cdylib to an x86_64-win VST3
  help          Show this help

`bundle` and `wrap` do not build the plugin. Build `lethalis-plugin`
and run `bundle` first. `wrap` fetches clap-wrapper 0.18.0 and does not
edit it. `validate` uses those bundles and does not sign them.
`wrap-windows` does not call Cargo either: build the Windows cdylib
with cargo-xwin first. It stages `Lethalis.clap` beside the VST3
module. GitLab runs tools/ci-linux.sh for the Linux checks and
tools/ci-windows-x64.sh for the Windows bundle."
    );
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn help_succeeds() {
        assert_eq!(run(std::iter::empty()), 0);
        assert_eq!(run(["help".to_owned()].into_iter()), 0);
    }

    #[test]
    fn an_unknown_command_fails() {
        assert_eq!(run(["nope".to_owned()].into_iter()), 2);
    }

    #[test]
    fn check_deps_accepts_this_workspace() {
        assert_eq!(run(["check-deps".to_owned()].into_iter()), 0);
    }

    #[test]
    fn check_deps_rejects_extra_arguments() {
        let args = ["check-deps".to_owned(), "--strict".to_owned()];
        assert_eq!(run(args.into_iter()), 2);
    }

    #[test]
    fn bundle_rejects_extra_arguments() {
        let args = ["bundle".to_owned(), "--strict".to_owned()];
        assert_eq!(run(args.into_iter()), 2);
    }

    #[test]
    fn wrap_rejects_extra_arguments() {
        let args = ["wrap".to_owned(), "--strict".to_owned()];
        assert_eq!(run(args.into_iter()), 2);
    }

    #[test]
    fn validate_rejects_extra_arguments() {
        let args = ["validate".to_owned(), "--strict".to_owned()];
        assert_eq!(run(args.into_iter()), 2);
    }

    #[test]
    fn wrap_windows_rejects_extra_arguments() {
        let args = ["wrap-windows".to_owned(), "--release".to_owned()];
        assert_eq!(run(args.into_iter()), 2);
    }
}
