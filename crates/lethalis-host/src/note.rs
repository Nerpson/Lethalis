// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sample-accurate note on and note off.

use crate::offset::SampleOffset;
use crate::range::{UnitIntervalError, unit_interval};

/// A MIDI note number outside `0..=127`.
///
/// # Examples
///
/// ```
/// use lethalis_host::NoteNumber;
///
/// let error = NoteNumber::new(128).expect_err("too high");
/// assert_eq!(error.note(), 128);
/// assert_eq!(error.to_string(), "MIDI note 128 is outside 0..=127");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "the rejected note number is discarded"]
pub struct NoteNumberError {
    note: u8,
}

impl NoteNumberError {
    /// The rejected note number.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn note(self) -> u8 {
        self.note
    }
}

impl std::fmt::Display for NoteNumberError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let note = self.note;
        write!(formatter, "MIDI note {note} is outside 0..=127")
    }
}

impl std::error::Error for NoteNumberError {}

/// MIDI note number, from 0 through 127.
///
/// Note 69 is A4. A note-off names the same number as the note-on it
/// releases. This boundary has no channel, port, or note id, and it does
/// not match the two events itself.
///
/// # Examples
///
/// ```
/// use lethalis_host::NoteNumber;
///
/// assert_eq!(NoteNumber::new(69).expect("A4").get(), 69);
/// assert!(NoteNumber::new(128).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[must_use = "the note number is discarded"]
pub struct NoteNumber(u8);

impl NoteNumber {
    /// MIDI note 0.
    pub const LOWEST: Self = Self(0);

    /// MIDI note 127.
    pub const HIGHEST: Self = Self(127);

    /// A note number, when `note` is inside `0..=127`.
    ///
    /// # Real-time safety
    ///
    /// Compares one integer. Does not allocate or lock.
    pub const fn new(note: u8) -> Result<Self, NoteNumberError> {
        if note > Self::HIGHEST.0 {
            Err(NoteNumberError { note })
        } else {
            Ok(Self(note))
        }
    }

    /// The MIDI note number.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Key velocity, normalised to `0..=1`.
///
/// Zero has no strength and one is full strength. Release velocity uses the
/// same range. The value is not a MIDI data byte: a byte of 127 is
/// [`MAX`](Self::MAX) only after the host has scaled it.
///
/// # Examples
///
/// ```
/// use lethalis_host::Velocity;
///
/// assert_eq!(Velocity::new(1.0).expect("full"), Velocity::MAX);
/// assert!(Velocity::new(-0.1).is_err());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[must_use = "the velocity is discarded"]
pub struct Velocity(f32);

impl Velocity {
    /// No strength.
    pub const MIN: Self = Self(0.0);

    /// Full strength.
    pub const MAX: Self = Self(1.0);

    /// A velocity of `value`, when `value` is inside `0..=1`.
    ///
    /// NaN and infinities are rejected. Negative zero is accepted and
    /// compares equal to [`MIN`](Self::MIN).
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

    /// The normalised velocity.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn get(self) -> f32 {
        self.0
    }
}

/// A note beginning at a sample offset.
///
/// # Examples
///
/// ```
/// use lethalis_host::{NoteNumber, NoteOn, SampleOffset, Velocity};
///
/// let event = NoteOn::new(
///     SampleOffset::new(64),
///     NoteNumber::new(69).expect("A4"),
///     Velocity::MAX,
/// );
/// assert_eq!(event.offset().samples(), 64);
/// assert_eq!(event.note().get(), 69);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "the note-on is discarded"]
pub struct NoteOn {
    offset: SampleOffset,
    note: NoteNumber,
    velocity: Velocity,
}

impl NoteOn {
    /// A note-on of `note` at `offset` with `velocity`.
    ///
    /// # Real-time safety
    ///
    /// Builds a copy of plain values. Does not allocate or lock.
    pub const fn new(offset: SampleOffset, note: NoteNumber, velocity: Velocity) -> Self {
        Self {
            offset,
            note,
            velocity,
        }
    }

    /// Sample offset inside the current block.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn offset(self) -> SampleOffset {
        self.offset
    }

    /// The MIDI note that starts.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn note(self) -> NoteNumber {
        self.note
    }

    /// Strength of the attack.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn velocity(self) -> Velocity {
        self.velocity
    }
}

/// A note ending at a sample offset.
///
/// The note number is the one the matching note-on used. This crate does
/// not find that note-on.
///
/// # Examples
///
/// ```
/// use lethalis_host::{NoteNumber, NoteOff, SampleOffset, Velocity};
///
/// let event = NoteOff::new(
///     SampleOffset::new(128),
///     NoteNumber::new(69).expect("A4"),
///     Velocity::MIN,
/// );
/// assert_eq!(event.offset().samples(), 128);
/// assert_eq!(event.velocity(), Velocity::MIN);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "the note-off is discarded"]
pub struct NoteOff {
    offset: SampleOffset,
    note: NoteNumber,
    velocity: Velocity,
}

impl NoteOff {
    /// A note-off of `note` at `offset` with release `velocity`.
    ///
    /// # Real-time safety
    ///
    /// Builds a copy of plain values. Does not allocate or lock.
    pub const fn new(offset: SampleOffset, note: NoteNumber, velocity: Velocity) -> Self {
        Self {
            offset,
            note,
            velocity,
        }
    }

    /// Sample offset inside the current block.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn offset(self) -> SampleOffset {
        self.offset
    }

    /// The MIDI note that ends.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn note(self) -> NoteNumber {
        self.note
    }

    /// Strength of the release.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn velocity(self) -> Velocity {
        self.velocity
    }
}

/// A note-on or a note-off, in the order the host delivered it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[must_use = "the note event is discarded"]
pub enum NoteEvent {
    /// A note beginning.
    On(NoteOn),
    /// A note ending.
    Off(NoteOff),
}

impl NoteEvent {
    /// Sample offset of the note-on or the note-off.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn offset(self) -> SampleOffset {
        match self {
            Self::On(event) => event.offset(),
            Self::Off(event) => event.offset(),
        }
    }

    /// MIDI note number of the note-on or the note-off.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn note(self) -> NoteNumber {
        match self {
            Self::On(event) => event.note(),
            Self::Off(event) => event.note(),
        }
    }

    /// Velocity of the note-on or the note-off.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    pub const fn velocity(self) -> Velocity {
        match self {
            Self::On(event) => event.velocity(),
            Self::Off(event) => event.velocity(),
        }
    }
}
