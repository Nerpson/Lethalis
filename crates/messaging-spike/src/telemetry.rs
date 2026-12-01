// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Latest-value snapshot published by the audio thread.
//!
//! Meters, the transport playhead and modulation values are overwritten every
//! block. The GUI wants the newest sample, not the history, so this is a
//! fixed-size value rather than a queue. Scope audio is a separate stream.

use crate::MAX_MOD_SOURCES;

/// One modulation source in a [`Telemetry`] snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModSample {
    /// [`crate::ModuleId`] of the source.
    pub id: u32,
    /// Value on voice 0. The product averages active voices here.
    pub average: f32,
    /// Value on the newest voice.
    pub newest: f32,
}

/// What the GUI reads once per frame.
///
/// The snapshot is bounded by [`MAX_MOD_SOURCES`]. Sources that are not on
/// screen are not copied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Telemetry {
    /// Generation of the program that rendered this block.
    pub generation: u64,
    /// Samples rendered since the engine was created. This is the transport playhead.
    pub sample_position: u64,
    /// Oscillator phase of the first oscillator, voice 0.
    pub playhead: f32,
    /// Peak absolute sample, duplicated into both meters (the spike renders mono).
    pub peak: [f32; 2],
    /// Block RMS, duplicated into both meters.
    pub rms: [f32; 2],
    /// Active voices. Zero when the program has no oscillator.
    pub voice_count: u32,
    /// Entries used in [`Self::mods`].
    pub mod_len: u32,
    /// Modulation values, valid for `0..mod_len`.
    pub mods: [ModSample; MAX_MOD_SOURCES],
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            generation: 0,
            sample_position: 0,
            playhead: 0.0,
            peak: [0.0, 0.0],
            rms: [0.0, 0.0],
            voice_count: 0,
            mod_len: 0,
            mods: [ModSample::default(); MAX_MOD_SOURCES],
        }
    }
}
