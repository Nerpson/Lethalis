// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Spike widgets for ADR-0005.
//!
//! Geometry, the 60 Hz frame cap and the HiDPI size rules are pure. The cable
//! ribbon is a wgpu shader, exercised headlessly on a software adapter by
//! [`render_fade_probe`]. The iced widget is only the embedding of that shader.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod cable;
mod frame;
mod gpu;
mod overlay;
mod scene;

pub use cable::{
    cursor_fade, distance, distance_to_bezier, fade_radii, half_width, ring_anchor, settle_sway,
    tessellate, Cable, FADE_INNER_LOGICAL, FADE_OUTER_LOGICAL, SEGMENTS,
};
pub use frame::{physical_extent, present_label, present_policy, FramePacer, PresentPolicy};
pub use gpu::{adapter_report, render_fade_probe, FadeImage, ProbeError, ProbeScene};
pub use overlay::CableOverlay;
pub use scene::{anchors_for, demo_cables, Anchors, KnobDrag, KnobScene};
