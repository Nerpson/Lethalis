// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Binary entry for `cargo xtask`. The commands live in the library.

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(xtask::run(env::args().skip(1)))
}
