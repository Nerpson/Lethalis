// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compiles a patch and runs it.
//!
//! A patch is edited off the audio thread and compiled into an immutable
//! program. The program is swapped in at a block boundary, and voice state
//! is carried across the swap. Voices, modulation, telemetry and the
//! real-time message queues live here.
//!
//! # Real-time safety
//!
//! The audio-thread half of this crate must not allocate or lock. The
//! control-thread half may. Each public function will say which half it
//! belongs to.

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_engine::NAME, "lethalis-engine");
/// ```
pub const NAME: &str = "lethalis-engine";

/// Workspace crates this crate links against, in architecture order.
///
/// The order is the one in the workspace documentation. The dependency
/// check compares sets, so reordering the list does not hide an edge.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_engine::DEPENDENCIES, ["lethalis-dsp", "lethalis-patch", "lethalis-host"]);
/// ```
pub const DEPENDENCIES: &[&str] = &[
    lethalis_dsp::NAME,
    lethalis_patch::NAME,
    lethalis_host::NAME,
];
