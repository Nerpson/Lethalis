// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The host boundary.
//!
//! Parameters, transport, MIDI events and plugin state cross here. The
//! engine and the editor depend on this crate instead of on a plugin
//! framework, so both can be tested with a double and neither knows which
//! format is loaded.
//!
//! # Real-time safety
//!
//! Calls that the audio thread makes through this boundary must not
//! allocate or lock. The concrete trait will say so on each method.

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_host::NAME, "lethalis-host");
/// ```
pub const NAME: &str = "lethalis-host";
