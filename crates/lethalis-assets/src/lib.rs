// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Imports wavetables and samples into the patch model.
//!
//! Decoding and mip-map building happen off the audio thread. The result is
//! plain data the engine can read without calling back into this crate.
//! SFZ and other multi-sample formats are out of scope until a later phase.
//!
//! # Real-time safety
//!
//! This crate is not used on the audio thread.

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_assets::NAME, "lethalis-assets");
/// ```
pub const NAME: &str = "lethalis-assets";

/// Workspace crates this crate links against, in architecture order.
///
/// The order is the one in the workspace documentation. The dependency
/// check compares sets, so reordering the list does not hide an edge.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_assets::DEPENDENCIES, ["lethalis-patch"]);
/// ```
pub const DEPENDENCIES: &[&str] = &[lethalis_patch::NAME];
