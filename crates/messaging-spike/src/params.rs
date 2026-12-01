// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Parameter base values shared by the control thread and the audio thread.
//!
//! A knob turn stores one float. It does not compile a program. The audio
//! thread smooths the stored value per sample.

use atomic_float::AtomicF32;
use std::sync::atomic::Ordering;

/// Index into a [`ParamBank`]. Slot 0 is the output gain in this spike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamId(pub u16);

/// Fixed table of atomic parameter bases, allocated when the engine is created.
#[derive(Debug)]
pub struct ParamBank {
    values: Box<[AtomicF32]>,
}

impl ParamBank {
    pub(crate) fn new(count: usize) -> Self {
        let values = (0..count)
            .map(|_| AtomicF32::new(1.0))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self { values }
    }

    /// Stores `value`. Returns `false` when `id` is outside the table.
    ///
    /// # Real-time safety
    ///
    /// A relaxed atomic store. No allocation and no lock. Safe on the GUI
    /// thread and on the audio thread.
    pub fn store(&self, id: ParamId, value: f32) -> bool {
        match self.values.get(id.0 as usize) {
            Some(slot) => {
                slot.store(value, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    pub(crate) fn load(&self, id: ParamId) -> f32 {
        self.values
            .get(id.0 as usize)
            .map(|slot| slot.load(Ordering::Relaxed))
            .unwrap_or(0.0)
    }
}
