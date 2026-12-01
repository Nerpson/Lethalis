// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The instrument editor.
//!
//! Views, tabs and panels are assembled here from `lethalis-widgets`. The
//! editor reads and writes the patch model and the host, and it never
//! depends on `lethalis-engine`.
//!
//! `unsafe` is forbidden. An editor bug must not be a memory-safety bug.

#![forbid(unsafe_code)]

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_gui::NAME, "lethalis-gui");
/// ```
pub const NAME: &str = "lethalis-gui";

/// Workspace crates this crate links against, in architecture order.
///
/// The order is the one in the workspace documentation. The dependency
/// check compares sets, so reordering the list does not hide an edge.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_gui::DEPENDENCIES, ["lethalis-widgets", "lethalis-patch", "lethalis-host"]);
/// ```
pub const DEPENDENCIES: &[&str] = &[
    lethalis_widgets::NAME,
    lethalis_patch::NAME,
    lethalis_host::NAME,
];
