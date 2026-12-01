// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

use lethalis_spike_nice_plug::Sine;
use nice_plug::prelude::*;

fn main() {
    nice_export_standalone::<Sine>();
}
