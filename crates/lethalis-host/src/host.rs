// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The host the engine and the editor call, and the double tests use.

use crate::gain::{Gain, GainChange};
use crate::note::{NoteEvent, NoteOff, NoteOn};
use crate::state::StateBlob;
use crate::voice::VoiceCount;

/// One recorded call, in the order it was delivered.
///
/// Reads are not calls. A [`HostDouble`] keeps every variant below until the
/// test drops the double. [`Host::clear_block`] does not remove them.
#[derive(Debug, Clone, PartialEq)]
#[must_use = "the recorded call is discarded"]
pub enum HostCall {
    /// [`Host::note_on`] was called.
    NoteOn(NoteOn),
    /// [`Host::note_off`] was called.
    NoteOff(NoteOff),
    /// [`Host::set_gain`] was called.
    SetGain(Gain),
    /// [`Host::change_gain`] was called.
    ChangeGain(GainChange),
    /// [`Host::set_state`] was called with these bytes.
    ///
    /// The blob is the bytes from that call, not whatever a later call stored.
    SetState(StateBlob),
    /// [`Host::publish_voice_count`] was called.
    PublishVoiceCount(VoiceCount),
}

/// Single-threaded boundary the engine and the editor use.
///
/// Sharing one `Host` across the audio thread and the GUI is not supported.
/// [`Gain`], [`VoiceCount`], and [`NoteEvent`] are plain data the engine can
/// move onto its own queues. This trait does not lock and it does not start
/// a thread.
///
/// # Real-time safety
///
/// Each method says whether an audio-thread host may call it. A host that is
/// on the audio thread must not allocate or lock in those methods.
/// [`HostDouble`] allocates when it records a call, so it is not an
/// audio-thread host.
pub trait Host {
    /// Deliver a note-on.
    ///
    /// The event is appended in delivery order. It is not sorted by sample
    /// offset, and it is not paired with a later note-off.
    ///
    /// # Real-time safety
    ///
    /// A host called from the audio thread must not allocate or lock.
    /// [`HostDouble`] allocates a log entry, so it is not that host.
    fn note_on(&mut self, event: NoteOn);

    /// Deliver a note-off.
    ///
    /// The event is appended in delivery order. The note number is not
    /// matched against an earlier note-on.
    ///
    /// # Real-time safety
    ///
    /// A host called from the audio thread must not allocate or lock.
    /// [`HostDouble`] allocates a log entry, so it is not that host.
    fn note_off(&mut self, event: NoteOff);

    /// Notes delivered since the last [`clear_block`](Self::clear_block), in
    /// delivery order.
    ///
    /// # Real-time safety
    ///
    /// Borrows stored events. Does not allocate or lock.
    #[must_use]
    fn notes(&self) -> &[NoteEvent];

    /// Set the gain base.
    ///
    /// This does not append a sample-accurate change. The editor, and a
    /// state that has already been parsed, use this. The base starts at
    /// [`Gain::SILENT`].
    ///
    /// # Real-time safety
    ///
    /// Not an audio-thread method. [`HostDouble`] allocates a log entry.
    fn set_gain(&mut self, gain: Gain);

    /// The gain base from the last [`set_gain`](Self::set_gain).
    ///
    /// [`Gain::SILENT`] until the first call. Sample-accurate changes do not
    /// affect this value.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    fn gain(&self) -> Gain;

    /// Record a sample-accurate change of the one gain.
    ///
    /// The change is appended in delivery order and does not replace the
    /// base returned by [`gain`](Self::gain).
    ///
    /// # Real-time safety
    ///
    /// A host called from the audio thread must not allocate or lock.
    /// [`HostDouble`] allocates a log entry, so it is not that host.
    fn change_gain(&mut self, change: GainChange);

    /// Gain changes since the last [`clear_block`](Self::clear_block), in
    /// delivery order.
    ///
    /// # Real-time safety
    ///
    /// Borrows stored changes. Does not allocate or lock.
    #[must_use]
    fn gain_changes(&self) -> &[GainChange];

    /// Replace the opaque state blob with `bytes`.
    ///
    /// The bytes are not parsed. A later call replaces the current blob
    /// instead of appending to it.
    ///
    /// # Real-time safety
    ///
    /// Copies the bytes and may allocate. Not an audio-thread method.
    fn set_state(&mut self, bytes: &[u8]);

    /// The current state blob.
    ///
    /// Empty until the first [`set_state`](Self::set_state).
    ///
    /// # Real-time safety
    ///
    /// Borrows the stored bytes. Does not allocate or lock. State is read
    /// off the audio thread.
    #[must_use]
    fn state(&self) -> &[u8];

    /// Publish a voice-count snapshot.
    ///
    /// The value replaces the previous snapshot. There is no upper bound.
    ///
    /// # Real-time safety
    ///
    /// A host called from the audio thread must not allocate or lock.
    /// [`HostDouble`] allocates a log entry, so it is not that host.
    fn publish_voice_count(&mut self, count: VoiceCount);

    /// The latest voice-count snapshot.
    ///
    /// [`VoiceCount::NONE`] before the first publish.
    ///
    /// # Real-time safety
    ///
    /// Returns a copy. Does not allocate or lock.
    fn voice_count(&self) -> VoiceCount;

    /// Drop the current block's notes and gain changes.
    ///
    /// The gain base, the state blob, and the voice-count snapshot stay.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate. Storage already reserved for the block is kept,
    /// so this does not deallocate either.
    fn clear_block(&mut self);
}

/// A host double that records the calls made on it.
///
/// The engine and the editor can be tested against this instead of a plugin
/// format. Reads return what the recorded calls stored. The log from
/// [`calls`](Self::calls) keeps every call, including calls whose bytes or
/// events [`Host::clear_block`] has since dropped from the current block.
///
/// # Examples
///
/// ```
/// use lethalis_host::{
///     Gain, Host, HostCall, HostDouble, NoteNumber, NoteOn, SampleOffset, Velocity,
/// };
///
/// let mut host = HostDouble::new();
/// host.note_on(NoteOn::new(
///     SampleOffset::new(64),
///     NoteNumber::new(69).expect("A4"),
///     Velocity::MAX,
/// ));
/// host.set_gain(Gain::UNITY);
/// assert!(matches!(host.calls()[0], HostCall::NoteOn(_)));
/// assert_eq!(host.gain(), Gain::UNITY);
/// ```
///
/// # Real-time safety
///
/// `note_on`, `note_off`, `set_gain`, `change_gain`, `set_state`, and
/// `publish_voice_count` push onto a log and may allocate. Do not call this
/// type from the audio thread. `notes`, `gain`, `gain_changes`, `state`,
/// `voice_count`, `calls`, and `clear_block` do not allocate. `clear_block`
/// also does not deallocate: it keeps the capacity of the note list and the
/// gain-change list.
#[derive(Debug, Clone, PartialEq)]
#[must_use = "the host double is discarded"]
pub struct HostDouble {
    calls: Vec<HostCall>,
    notes: Vec<NoteEvent>,
    gain: Gain,
    gain_changes: Vec<GainChange>,
    state: StateBlob,
    voice_count: VoiceCount,
}

impl HostDouble {
    /// An empty double: silence, no notes, no state, no sounding voices.
    ///
    /// # Real-time safety
    ///
    /// Builds empty logs. Not an audio-thread method.
    pub const fn new() -> Self {
        Self {
            calls: Vec::new(),
            notes: Vec::new(),
            gain: Gain::SILENT,
            gain_changes: Vec::new(),
            state: StateBlob::empty(),
            voice_count: VoiceCount::NONE,
        }
    }

    /// Every recorded call, in delivery order.
    ///
    /// [`Host::clear_block`] does not remove entries.
    ///
    /// # Real-time safety
    ///
    /// Borrows the log. Does not allocate or lock. The log is for tests.
    #[must_use]
    pub const fn calls(&self) -> &[HostCall] {
        self.calls.as_slice()
    }
}

impl Default for HostDouble {
    fn default() -> Self {
        Self::new()
    }
}

impl Host for HostDouble {
    fn note_on(&mut self, event: NoteOn) {
        self.calls.push(HostCall::NoteOn(event));
        self.notes.push(NoteEvent::On(event));
    }

    fn note_off(&mut self, event: NoteOff) {
        self.calls.push(HostCall::NoteOff(event));
        self.notes.push(NoteEvent::Off(event));
    }

    fn notes(&self) -> &[NoteEvent] {
        &self.notes
    }

    fn set_gain(&mut self, gain: Gain) {
        self.calls.push(HostCall::SetGain(gain));
        self.gain = gain;
    }

    fn gain(&self) -> Gain {
        self.gain
    }

    fn change_gain(&mut self, change: GainChange) {
        self.calls.push(HostCall::ChangeGain(change));
        self.gain_changes.push(change);
    }

    fn gain_changes(&self) -> &[GainChange] {
        &self.gain_changes
    }

    fn set_state(&mut self, bytes: &[u8]) {
        let state = StateBlob::new(bytes);
        self.calls.push(HostCall::SetState(state.clone()));
        self.state = state;
    }

    fn state(&self) -> &[u8] {
        self.state.as_bytes()
    }

    fn publish_voice_count(&mut self, count: VoiceCount) {
        self.calls.push(HostCall::PublishVoiceCount(count));
        self.voice_count = count;
    }

    fn voice_count(&self) -> VoiceCount {
        self.voice_count
    }

    fn clear_block(&mut self) {
        self.notes.clear();
        self.gain_changes.clear();
    }
}

#[cfg(test)]
mod tests {
    use crate::{Gain, NoteEvent, StateBlob, VoiceCount};

    use super::HostDouble;

    #[test]
    fn values_can_move_to_another_thread() {
        fn assert_send<T: Send>() {}
        assert_send::<HostDouble>();
        assert_send::<Gain>();
        assert_send::<NoteEvent>();
        assert_send::<StateBlob>();
        assert_send::<VoiceCount>();
    }
}
