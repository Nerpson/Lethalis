// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The host boundary.
//!
//! The engine and the editor depend on [`Host`] instead of a plugin format.
//! Tests put a [`HostDouble`] in its place. The double records every note,
//! gain write, state replacement, and voice-count publish, in delivery order.
//!
//! What crosses the boundary:
//!
//! - sample-accurate note on and note off
//! - one normalised gain in `0..=1`, and sample-accurate changes of that gain
//! - an opaque state blob
//! - a voice-count snapshot
//!
//! A note carries a MIDI note number (`0..=127`) and a velocity in `0..=1`.
//! It has no channel, port, or note id. A sample offset is not checked
//! against the block length. Nothing here matches a note-off to a note-on,
//! or drops a note because too many are already held.
//!
//! [`Host::set_gain`] stores the gain base. [`Host::change_gain`] appends a
//! change for the current block and leaves the base as it was.
//! [`Host::clear_block`] drops the block's notes and gain changes. The call
//! log, the base, the state blob, and the voice count stay.
//!
//! State is raw bytes. This crate does not parse them. The voice count is a
//! `u32` with no upper bound. [`Host`] is single-threaded: the values are
//! plain data, and this crate does not lock or share them across threads.
//!
//! Transport, note expressions, and the fixed pool of macros and automation
//! slots are not part of this boundary.
//!
//! # Real-time safety
//!
//! An audio-thread method on [`Host`] must not allocate or lock.
//! [`HostDouble`] allocates when it records a call, so it is not for the
//! audio thread. Reading a value back does not allocate.

mod gain;
mod host;
mod note;
mod offset;
mod range;
mod state;
mod voice;

pub use gain::{Gain, GainChange};
pub use host::{Host, HostCall, HostDouble};
pub use note::{NoteEvent, NoteNumber, NoteNumberError, NoteOff, NoteOn, Velocity};
pub use offset::SampleOffset;
pub use range::UnitIntervalError;
pub use state::StateBlob;
pub use voice::VoiceCount;

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_host::NAME, "lethalis-host");
/// ```
pub const NAME: &str = "lethalis-host";
