// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Records which thread actually runs a destructor.
//!
//! basedrop's audio-side drop only enqueues a pointer. The destructor runs
//! inside [`crate::Control::collect`]. The log is a fixed atomic table so the
//! destructor itself does not allocate, on whichever thread it runs.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Token stored by the thread that stands in for the audio callback.
pub const AUDIO_TOKEN: u64 = 1;

/// Token stored by the thread that collects retired programs.
pub const CONTROL_TOKEN: u64 = 2;

/// [`DropEvent::kind`] for a compiled program.
pub const DROP_PROGRAM: u64 = 1;

/// [`DropEvent::kind`] for the shared wavetable held by a program.
pub const DROP_WAVETABLE: u64 = 2;

const EVENT_CAP: usize = 128;

thread_local! {
    static TOKEN: Cell<u64> = const { Cell::new(0) };
}

/// Remembers `token` for destructors that run later on this thread.
pub fn set_thread_token(token: u64) {
    TOKEN.with(|slot| slot.set(token));
}

/// Token of the current thread, or `0` when nobody set one.
pub fn thread_token() -> u64 {
    TOKEN.with(|slot| slot.get())
}

/// One destructor observed by a [`DropLog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropEvent {
    /// Generation of the retired program.
    pub generation: u64,
    /// [`DROP_PROGRAM`] or [`DROP_WAVETABLE`].
    pub kind: u64,
    /// [`thread_token`] of the thread that ran the destructor.
    pub thread: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct DropLog {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    len: AtomicUsize,
    generations: [AtomicU64; EVENT_CAP],
    kinds: [AtomicU64; EVENT_CAP],
    threads: [AtomicU64; EVENT_CAP],
}

impl DropLog {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                len: AtomicUsize::new(0),
                generations: std::array::from_fn(|_| AtomicU64::new(0)),
                kinds: std::array::from_fn(|_| AtomicU64::new(0)),
                threads: std::array::from_fn(|_| AtomicU64::new(0)),
            }),
        }
    }

    pub(crate) fn probe(&self, generation: u64, kind: u64) -> DropProbe {
        DropProbe {
            generation,
            kind,
            log: self.clone(),
        }
    }

    pub(crate) fn snapshot(&self) -> Vec<DropEvent> {
        let count = self.inner.len.load(Ordering::Acquire).min(EVENT_CAP);
        (0..count)
            .map(|index| DropEvent {
                generation: self.inner.generations[index].load(Ordering::Relaxed),
                kind: self.inner.kinds[index].load(Ordering::Relaxed),
                thread: self.inner.threads[index].load(Ordering::Relaxed),
            })
            .collect()
    }

    fn record(&self, generation: u64, kind: u64) {
        let index = self.inner.len.fetch_add(1, Ordering::Relaxed);
        if index < EVENT_CAP {
            self.inner.generations[index].store(generation, Ordering::Relaxed);
            self.inner.kinds[index].store(kind, Ordering::Relaxed);
            self.inner.threads[index].store(thread_token(), Ordering::Relaxed);
        }
    }
}

pub(crate) struct DropProbe {
    generation: u64,
    kind: u64,
    log: DropLog,
}

impl Drop for DropProbe {
    fn drop(&mut self) {
        self.log.record(self.generation, self.kind);
    }
}
