// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Load a DLL in this process and check its COFF machine.
//!
//! `arm64-load <dll> <ok|fail> <aa64|a641>`
//!
//! `ok` means `LoadLibraryW` must succeed. `fail` means it must not. The
//! machine is checked either way: `aa64` is native ARM64 (`0xAA64`), `a641`
//! is ARM64EC (`0xA641`).

use std::env;
use std::fs;
use std::process::ExitCode;

const MACHINE_ARM64: u16 = 0xAA64;
const MACHINE_ARM64EC: u16 = 0xA641;

fn main() -> ExitCode {
    let mut args = env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: arm64-load <dll> <ok|fail> <aa64|a641>");
        return ExitCode::from(2);
    };
    let Some(expect_load) = args.next() else {
        eprintln!("missing ok|fail");
        return ExitCode::from(2);
    };
    let Some(expect_machine) = args.next() else {
        eprintln!("missing aa64|a641");
        return ExitCode::from(2);
    };
    let expected = match expect_machine.as_str() {
        "aa64" => MACHINE_ARM64,
        "a641" => MACHINE_ARM64EC,
        other => {
            eprintln!("unknown machine token {other}");
            return ExitCode::from(2);
        }
    };
    let want_ok = match expect_load.as_str() {
        "ok" => true,
        "fail" => false,
        other => {
            eprintln!("unknown load token {other}");
            return ExitCode::from(2);
        }
    };

    match coff_machine(&path) {
        Ok(machine) if machine == expected => {}
        Ok(machine) => {
            eprintln!("{path}: COFF machine {machine:#06x}, expected {expected:#06x}");
            return ExitCode::from(1);
        }
        Err(error) => {
            eprintln!("{path}: {error}");
            return ExitCode::from(1);
        }
    }

    let loaded = load_library(&path);
    if loaded == want_ok {
        println!(
            "{path}: machine {expected:#06x}, load {}",
            if loaded { "ok" } else { "refused" }
        );
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "{path}: LoadLibraryW {}, wanted {}",
            if loaded { "succeeded" } else { "failed" },
            if want_ok { "success" } else { "failure" }
        );
        ExitCode::from(1)
    }
}

fn coff_machine(path: &str) -> Result<u16, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err("not a PE file".to_string());
    }
    let e_lfanew = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    let pe = e_lfanew
        .checked_add(6)
        .ok_or_else(|| "PE offset overflow".to_string())?;
    if bytes.len() < pe || &bytes[e_lfanew..e_lfanew + 4] != b"PE\0\0" {
        return Err("missing PE signature".to_string());
    }
    Ok(u16::from_le_bytes(
        bytes[e_lfanew + 4..e_lfanew + 6].try_into().unwrap(),
    ))
}

fn load_library(path: &str) -> bool {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a null-terminated UTF-16 path that outlives the call.
    // A null handle is a failed load. A non-null handle is freed before return.
    unsafe {
        let module = LoadLibraryW(wide.as_ptr());
        if module.is_null() {
            false
        } else {
            FreeLibrary(module);
            true
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut core::ffi::c_void;
    fn FreeLibrary(module: *mut core::ffi::c_void) -> i32;
}
