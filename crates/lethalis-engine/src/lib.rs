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
//! The walking skeleton's callback is [`SineRenderer::process`]. It mixes
//! the eight scalar sines from the host's notes and gain, and publishes how
//! many envelopes have not finished. [`SineRenderer::save`] hands the host
//! schema v0 bytes for that gain base, and [`SineRenderer::load`] parses
//! them off the audio thread.
//!
//! # Real-time safety
//!
//! The audio-thread half of this crate must not allocate or lock. The
//! control-thread half may. Each public function will say which half it
//! belongs to.
//!
//! Debug test builds install `assert_no_alloc` as the global allocator and
//! wrap the audio callback. That crate is a dev-dependency of this package
//! and of the CLAP tests in `lethalis-plugin`. A debug or release build of
//! the plugin does not link it.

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

// Debug tests count allocations with `assert_no_alloc`. Release mode compiles
// that allocator out (`disable_release` is the crate default), so this static
// is debug-only too. One crate can install only one global allocator;
// audio-callback tests share this one and must not declare another.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static TEST_ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[cfg(test)]
mod alloc_guard;
mod denormals;
mod render;

pub use render::{SineRenderer, VoiceCountSnapshot};
