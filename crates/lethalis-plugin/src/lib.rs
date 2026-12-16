// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Format exports for Lethalis.
//!
//! This is the only crate that depends on a plugin framework. The CLAP
//! cdylib is [`shell`]. VST3 and the standalone app are a projection of
//! that CLAP, built by `cargo xtask wrap` from clap-wrapper 0.18.0. This
//! crate does not link the wrapper. Audio Unit is not built. ADR-0002
//! records the route and is still proposed.
//!
//! Permanent host identifiers are in [`identity`]. They were generated
//! once and are covered by tests that recompute the VST3 class ids.
//! [`shell`] reads those constants and does not keep a second copy.
//!
//! `unsafe` is allowed here because the format bindings need it. Every
//! `unsafe` block needs a `// SAFETY:` comment. The CLAP entry macro owns
//! the `unsafe` it expands; [`shell`] does not add a block of its own.
//!
//! [`identity`]: crate::identity
//! [`shell`]: crate::shell

mod audio;
mod guard;
pub mod gui;
mod host_pump;
pub mod identity;
mod params;
mod shared;
pub mod shell;
mod state;
#[cfg(target_os = "windows")]
mod win_embed;

pub use guard::catch_audio_panic;
pub use shell::LethalisPlugin;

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
/// assert_eq!(
///     lethalis_plugin::DEPENDENCIES,
///     ["lethalis-engine", "lethalis-host", "lethalis-gui", "lethalis-assets"]
/// );
/// ```
pub const DEPENDENCIES: &[&str] = &[
    lethalis_engine::NAME,
    lethalis_host::NAME,
    lethalis_gui::NAME,
    lethalis_assets::NAME,
];
