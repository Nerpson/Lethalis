// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Opaque plugin state.

/// Bytes the host stores for the plugin.
///
/// The blob is replaced whole. This crate does not parse it, so a schema
/// version, a truncated buffer, or a gain outside `0..=1` is still stored.
/// The patch crate is what accepts or rejects the bytes.
///
/// # Examples
///
/// ```
/// use lethalis_host::StateBlob;
///
/// let blob = StateBlob::new(br#"{"schema":0,"gain":2}"#);
/// assert_eq!(blob.as_bytes(), br#"{"schema":0,"gain":2}"#);
/// assert_eq!(StateBlob::default().as_bytes(), b"");
/// ```
///
/// # Real-time safety
///
/// [`new`](Self::new) copies the bytes and may allocate. [`empty`](Self::empty)
/// does not allocate. Neither belongs on the audio thread.
/// [`as_bytes`](Self::as_bytes) only borrows the stored bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[must_use = "the state blob is discarded"]
pub struct StateBlob {
    bytes: Vec<u8>,
}

impl StateBlob {
    /// A blob that owns a copy of `bytes`.
    ///
    /// # Real-time safety
    ///
    /// Copies the bytes and may allocate. Not an audio-thread method.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
        }
    }

    /// An empty blob.
    ///
    /// # Real-time safety
    ///
    /// Builds an empty buffer and does not allocate.
    pub const fn empty() -> Self {
        Self { bytes: Vec::new() }
    }

    /// The stored bytes.
    ///
    /// # Real-time safety
    ///
    /// Borrows the stored bytes. Does not allocate or lock.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// `true` when the blob holds no bytes.
    ///
    /// # Real-time safety
    ///
    /// Reads the length. Does not allocate or lock.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

impl AsRef<[u8]> for StateBlob {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}
