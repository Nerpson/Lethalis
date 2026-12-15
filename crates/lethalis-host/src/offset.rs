// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sample position of an event inside one audio block.

/// Samples from the first sample of the current block.
///
/// Zero is that first sample. Any `u32` is a valid offset: this crate does
/// not know the block length, so it does not clamp. The engine decides
/// whether the offset falls inside the block it is rendering.
///
/// # Examples
///
/// ```
/// use lethalis_host::SampleOffset;
///
/// assert_eq!(SampleOffset::new(64).samples(), 64);
/// assert_eq!(SampleOffset::default().samples(), 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[must_use = "the offset is discarded"]
pub struct SampleOffset(u32);

impl SampleOffset {
    /// Offset of `samples` from the start of the block.
    ///
    /// # Real-time safety
    ///
    /// Builds a copy of an integer. Does not allocate or lock.
    pub const fn new(samples: u32) -> Self {
        Self(samples)
    }

    /// Samples from the start of the block.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn samples(self) -> u32 {
        self.0
    }
}
