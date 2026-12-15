// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! How many voices are sounding.

/// A voice-count snapshot.
///
/// The number is how many voices are sounding at the moment it was
/// published. It is not a history. There is no upper bound here: a limit
/// such as eight voices belongs to the engine, which simply publishes a
/// smaller count.
///
/// # Examples
///
/// ```
/// use lethalis_host::VoiceCount;
///
/// assert_eq!(VoiceCount::NONE.get(), 0);
/// assert_eq!(VoiceCount::new(8).get(), 8);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[must_use = "the voice count is discarded"]
pub struct VoiceCount(u32);

impl VoiceCount {
    /// No voices sounding.
    pub const NONE: Self = Self(0);

    /// A snapshot of `count` sounding voices.
    ///
    /// # Real-time safety
    ///
    /// Builds a copy of an integer. Does not allocate or lock.
    pub const fn new(count: u32) -> Self {
        Self(count)
    }

    /// How many voices were sounding.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}
