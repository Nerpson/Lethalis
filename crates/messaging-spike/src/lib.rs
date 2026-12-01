// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Throwaway prototype of the Lethalis GUI ↔ control ↔ audio thread pipeline.
//!
//! This crate lives on `spike/thread-messaging` and is not part of the product
//! workspace. It exists to prove the messaging shape in
//! [ADR-0006](https://gitlab.com/Nerpson/lethalis/-/blob/feature/5-adr-0006-messaging/docs/adr/0006-thread-messaging.md):
//!
//! * structural edits compile into an `EngineProgram` on the control thread;
//! * the program is handed to the audio thread through an [`rtrb`] ring and
//!   swapped at a block boundary;
//! * voice state for modules that survive the edit is copied, then the old
//!   program is retired through [`basedrop`] and freed on the control thread;
//! * knob changes are [`atomic_float`] stores and never recompile;
//! * meters, playheads and modulation values return through a
//!   [`triple_buffer`];
//! * a decimated scope returns through a second [`rtrb`] ring.
//!
//! # Real-time safety
//!
//! [`Audio::process`] allocates nothing and takes no lock. Debug and test
//! builds of the product wrap that call in `assert_no_alloc`. This spike does
//! the same from its tests.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod drop_log;
mod params;
mod pipeline;
mod program;
mod telemetry;

pub use drop_log::{
    set_thread_token, thread_token, DropEvent, AUDIO_TOKEN, CONTROL_TOKEN, DROP_PROGRAM,
    DROP_WAVETABLE,
};
pub use params::{ParamBank, ParamId};
pub use pipeline::{Audio, Control, EngineLink};
pub use program::{ModuleId, ModuleKind, PatchEdit};
pub use telemetry::{ModSample, Telemetry};

/// Voices preallocated for every module. The product uses the patch's
/// `max_voices`; two is enough to show that every voice slot is copied.
pub const VOICES: usize = 2;

/// Fixed parameter slots. A knob writes one of these; it does not recompile.
pub const PARAM_COUNT: usize = 16;

/// Modulation sources published in one telemetry snapshot. The GUI subscribes
/// to the sources on screen; unlimited modules do not mean an unlimited snapshot.
pub const MAX_MOD_SOURCES: usize = 64;

/// Program and note commands waiting between the control thread and the audio thread.
pub const COMMAND_CAPACITY: usize = 32;

/// Commands applied at one block boundary. The rest stay in the ring.
pub const MAX_COMMANDS_PER_BLOCK: usize = 8;

/// Samples a retired program is held before it is queued for collection.
///
/// The product fade is about 5 ms. The spike uses a fixed length so tests can
/// reach the drop without depending on the sample rate.
pub const FADE_SAMPLES: u32 = 64;

/// Scope samples queued for the GUI. A full ring drops the new sample.
pub const SCOPE_CAPACITY: usize = 1024;

/// Per-sample phase advance for oscillator stand-ins. Exact in `f32`.
pub const PHASE_STEP: f32 = 0.25;

/// Per-sample filter-memory advance. Exact in `f32`.
pub const FILTER_STEP: f32 = 0.25;

/// One-pole coefficient applied to every parameter, every sample.
pub const GAIN_COEFF: f32 = 0.05;

/// Parameter slot smoothed into the output gain.
pub const GAIN_PARAM: ParamId = ParamId(0);

#[cfg(test)]
#[global_allocator]
static TEST_ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

#[cfg(test)]
mod alts;

#[cfg(test)]
mod tests;
