// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Standalone window for the GUI spike.
//!
//! Prints the wgpu adapters first so a headless log records whether the window
//! is on a hardware device or on lavapipe. The fade regression itself forces
//! the software adapter; see `lethalis_widgets::render_fade_probe`.

use lethalis_plugin::GuiSpike;
use nice_plug::prelude::*;

fn main() {
    eprintln!("{}", lethalis_widgets::adapter_report());
    nice_export_standalone::<GuiSpike>();
}
