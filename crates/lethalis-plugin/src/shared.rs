// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Values the main thread and the audio thread both read.
//!
//! The gain base and the voice count are atomics. The audio callback stores
//! them. `save` and `load` run on the main thread and use the gain. Nothing
//! here locks.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use clack_plugin::prelude::PluginShared;
use lethalis_host::{Gain, VoiceCount};

use crate::params::GAIN_DEFAULT;

/// Host base and the latest voice-count snapshot.
///
/// The gain starts at [`GAIN_DEFAULT`]. The voice count starts at zero and
/// is replaced after each block with the engine's
/// [`VoiceCountSnapshot`](lethalis_engine::VoiceCountSnapshot).
pub struct ShellShared {
    /// CLAP plain value, as `f64` bits. `0.8` stays `0.8` until a gain is stored.
    gain: AtomicU64,
    voices: AtomicU32,
}

impl ShellShared {
    /// A silent voice count and the skeleton's default gain.
    ///
    /// # Real-time safety
    ///
    /// Not an audio-thread constructor. The atomics themselves are what the
    /// callback stores into later.
    #[must_use]
    pub fn new() -> Self {
        Self {
            gain: AtomicU64::new(GAIN_DEFAULT.to_bits()),
            voices: AtomicU32::new(0),
        }
    }

    /// CLAP plain value of the gain base.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic load. Does not allocate or lock.
    #[must_use]
    pub fn plain_gain(&self) -> f64 {
        f64::from_bits(self.gain.load(Ordering::Relaxed))
    }

    /// The gain base.
    ///
    /// A bit pattern that is not a [`Gain`] reads back as silence.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic load. Does not allocate or lock.
    #[must_use = "the gain base is discarded"]
    pub fn gain(&self) -> Gain {
        #[allow(clippy::cast_possible_truncation)]
        let value = self.plain_gain() as f32;
        Gain::new(value).unwrap_or(Gain::SILENT)
    }

    /// Replace the gain base.
    ///
    /// Sample-accurate changes inside a block are recorded separately and
    /// then stored here when the block ends.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic store. Does not allocate or lock.
    pub fn set_gain(&self, gain: Gain) {
        self.gain
            .store(f64::from(gain.get()).to_bits(), Ordering::Relaxed);
    }

    /// Voices sounding after the last block.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic load. Does not allocate or lock.
    #[must_use = "the voice count is discarded"]
    pub fn voice_count(&self) -> VoiceCount {
        VoiceCount::new(self.voices.load(Ordering::Relaxed))
    }

    /// Publish the count taken from the engine snapshot.
    ///
    /// # Real-time safety
    ///
    /// One relaxed atomic store. Does not allocate or lock.
    pub fn set_voice_count(&self, count: VoiceCount) {
        self.voices.store(count.get(), Ordering::Relaxed);
    }
}

impl PluginShared<'_> for ShellShared {}

impl Default for ShellShared {
    fn default() -> Self {
        Self::new()
    }
}
