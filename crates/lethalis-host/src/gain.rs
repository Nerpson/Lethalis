// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one normalised gain.

use crate::offset::SampleOffset;
use crate::range::{UnitIntervalError, unit_interval};

/// Gain in the closed range `0..=1`.
///
/// Zero is silence and one is unity. This is the only gain the boundary
/// carries. The value a plugin announces as its starting parameter is not
/// stored here; a new gain is [`SILENT`](Self::SILENT) until a host sets it.
///
/// # Examples
///
/// ```
/// use lethalis_host::Gain;
///
/// assert_eq!(Gain::new(0.0).expect("silent"), Gain::SILENT);
/// assert_eq!(Gain::new(1.0).expect("unity"), Gain::UNITY);
/// assert!(Gain::new(f32::NAN).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[must_use = "the gain is discarded"]
pub struct Gain(f32);

impl Gain {
    /// Silence.
    pub const SILENT: Self = Self(0.0);

    /// Unity gain.
    pub const UNITY: Self = Self(1.0);

    /// A gain of `value`, when `value` is inside `0..=1`.
    ///
    /// NaN and infinities are rejected. Negative zero is accepted and
    /// compares equal to [`SILENT`](Self::SILENT).
    ///
    /// # Real-time safety
    ///
    /// Compares one float. Does not allocate or lock.
    pub const fn new(value: f32) -> Result<Self, UnitIntervalError> {
        match unit_interval(value) {
            Ok(value) => Ok(Self(value)),
            Err(error) => Err(error),
        }
    }

    /// The normalised value.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn get(self) -> f32 {
        self.0
    }
}

/// A change of [`Gain`] at one sample inside the current block.
///
/// This is the same gain as the base, positioned in the block. Applying it
/// does not replace the base; the host keeps both.
///
/// # Examples
///
/// ```
/// use lethalis_host::{Gain, GainChange, SampleOffset};
///
/// let change = GainChange::new(SampleOffset::new(64), Gain::UNITY);
/// assert_eq!(change.offset().samples(), 64);
/// assert_eq!(change.gain(), Gain::UNITY);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "the gain change is discarded"]
pub struct GainChange {
    offset: SampleOffset,
    gain: Gain,
}

impl GainChange {
    /// A change to `gain` at `offset`.
    ///
    /// # Real-time safety
    ///
    /// Builds a copy of two plain values. Does not allocate or lock.
    pub const fn new(offset: SampleOffset, gain: Gain) -> Self {
        Self { offset, gain }
    }

    /// Where in the block the gain takes the new value.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn offset(self) -> SampleOffset {
        self.offset
    }

    /// The gain from this sample onward, until a later change.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn gain(self) -> Gain {
        self.gain
    }
}
