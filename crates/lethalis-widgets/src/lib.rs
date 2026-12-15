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
//! eases to a new value over 200 ms, cubic in-out. A [`Cable`] in that frame
//! is a cubic bezier that fades around the cursor. The renderer uses iced's
//! system font. Inter is not bundled in this crate.
//!
//! [`VoiceMeter`] draws how many voices are sounding against a capacity
//! the caller supplies. [`draw_skeleton`] paints that meter, a resting
//! [`Knob`], and one [`Cable`] into the same headless frame.

mod cable;
mod frame;
mod gpu;
mod knob;
mod skeleton;
mod voice_meter;

pub use cable::{Cable, FADE_INNER, FADE_OUTER, RibbonVertex, SEGMENTS, cursor_fade, fade_radii};
pub use frame::{Adapter, ClearColour, Frame, FrameError, FrameSize, draw_frame};
pub use gpu::{CablePipeline, CablePrimitive};
pub use knob::Knob;
pub use skeleton::{LogicalPoint, LogicalRect, Skeleton, draw_skeleton};
pub use voice_meter::{VOICE_METER_COLOUR, VoiceMeter, VoiceMeterError};

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_widgets::NAME, "lethalis-widgets");
/// ```
pub const NAME: &str = "lethalis-widgets";
