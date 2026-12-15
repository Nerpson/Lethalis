// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The editor's widget kit.
//!
//! Knobs, meters and the modulation cables live here, including the motion
//! tokens those widgets share. The crate knows how to draw and how to hit
//! test. It does not own the patch and it does not talk to the host.
//!
//! [`draw_frame`] paints one iced frame on wgpu's software adapter and does
//! not open a window, so a later widget test has a frame to sample. [`Knob`]
//! eases to a new value over 200 ms, cubic in-out. The renderer uses iced's
//! system font. Inter is not bundled in this crate.

mod frame;
mod knob;

pub use frame::{Adapter, ClearColour, Frame, FrameError, FrameSize, draw_frame};
pub use knob::Knob;

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_widgets::NAME, "lethalis-widgets");
/// ```
pub const NAME: &str = "lethalis-widgets";
