// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Format exports for Lethalis.
//!
//! This is the only crate that will depend on a plugin framework. CLAP,
//! VST3 and the standalone app are exported from here. Audio Unit support
//! is a wrapper around the CLAP build and is not part of this crate's
//! dependency graph.
//!
//! Permanent host identifiers are in [`identity`]. They were generated
//! once and are covered by tests that recompute the VST3 class ids.
//!
//! `unsafe` is allowed here because the format bindings need it. Every
//! `unsafe` block needs a `// SAFETY:` comment.
//!
//! [`identity`]: crate::identity

pub mod identity;

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_plugin::NAME, "lethalis-plugin");
/// ```
pub const NAME: &str = "lethalis-plugin";

/// Workspace crates this crate links against, in architecture order.
///
/// The order is the one in the workspace documentation. The dependency
/// check compares sets, so reordering the list does not hide an edge.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_plugin::DEPENDENCIES, ["lethalis-engine", "lethalis-gui", "lethalis-assets"]);
/// ```
pub const DEPENDENCIES: &[&str] = &[
    lethalis_engine::NAME,
    lethalis_gui::NAME,
    lethalis_assets::NAME,
];
