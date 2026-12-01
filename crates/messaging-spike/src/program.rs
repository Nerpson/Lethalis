// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Patch edits and the immutable program the audio thread runs.
//!
//! Compiling allocates. It runs on the control thread. The audio thread only
//! copies voice state from the program it is already playing into the new one.

use crate::drop_log::{DropLog, DropProbe, DROP_PROGRAM, DROP_WAVETABLE};
use crate::VOICES;
use basedrop::{Handle, Owned, Shared};

/// Stable identity of a module. Survives a recompile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ModuleId(pub u32);

/// Module kind baked into a program. A kind change does not keep voice state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleKind {
    /// Advances a phase. Stands in for an oscillator.
    Osc,
    /// Advances a memory. Stands in for a filter.
    Filter,
    /// Advances a phase. Stands in for an envelope.
    Env,
    /// Advances a phase. Stands in for an LFO.
    Lfo,
}

/// One structural change. Parameter knobs are not edits: they do not recompile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PatchEdit {
    /// Inserts a module, or replaces the kind when `id` is already present.
    AddModule {
        /// Identity to insert or replace.
        id: ModuleId,
        /// Kind stored for that identity.
        kind: ModuleKind,
    },
    /// Removes a module. A missing id is ignored.
    RemoveModule {
        /// Identity to remove.
        id: ModuleId,
    },
    /// Value baked into the program at compile time.
    ///
    /// The product has no such field. The spike uses it as a stand-in for any
    /// data the compiler freezes into the program, so tests can see which
    /// program rendered a block.
    SetMark(f32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub id: ModuleId,
    pub kind: ModuleKind,
    pub state_index: u16,
}

/// Per-voice memory. Both sides of a swap preallocate this, so migration copies.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct VoiceState {
    pub phase: f32,
    pub filter_mem: f32,
}

pub(crate) struct Wavetable {
    pub samples: [f32; 8],
    /// Runs when the collector frees the table, not when the audio thread drops a handle.
    _probe: DropProbe,
}

pub(crate) struct EngineProgram {
    pub generation: u64,
    pub mark: f32,
    pub nodes: Box<[Node]>,
    pub voices: Box<[VoiceState]>,
    pub wavetable: Shared<Wavetable>,
    /// Runs when the collector frees the program, not when the audio thread retires it.
    _probe: DropProbe,
}

#[derive(Debug)]
pub(crate) struct Patch {
    modules: Vec<Module>,
    mark: f32,
    next_generation: u64,
    dirty: bool,
}

#[derive(Clone, Copy, Debug)]
struct Module {
    id: ModuleId,
    kind: ModuleKind,
}

impl Patch {
    pub(crate) fn new() -> Self {
        Self {
            modules: Vec::new(),
            mark: 0.0,
            next_generation: 0,
            dirty: false,
        }
    }

    pub(crate) fn apply(&mut self, edit: PatchEdit) {
        match edit {
            PatchEdit::AddModule { id, kind } => {
                if let Some(module) = self.modules.iter_mut().find(|module| module.id == id) {
                    module.kind = kind;
                } else {
                    self.modules.push(Module { id, kind });
                }
            }
            PatchEdit::RemoveModule { id } => {
                self.modules.retain(|module| module.id != id);
            }
            PatchEdit::SetMark(mark) => self.mark = mark,
        }
        self.dirty = true;
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// Allocates a new program. Call on the control thread only.
    pub(crate) fn compile(&mut self, handle: &Handle, log: &DropLog) -> Owned<EngineProgram> {
        self.next_generation += 1;
        let generation = self.next_generation;
        let mut nodes = Vec::with_capacity(self.modules.len());
        for (index, module) in self.modules.iter().enumerate() {
            let state_index = index
                .checked_mul(VOICES)
                .expect("module index fits in a voice table");
            assert!(
                state_index <= u16::MAX as usize,
                "spike voice table exceeds u16; the product index is u32"
            );
            nodes.push(Node {
                id: module.id,
                kind: module.kind,
                state_index: state_index as u16,
            });
        }
        let voices = vec![VoiceState::default(); self.modules.len() * VOICES].into_boxed_slice();
        let wavetable = Shared::new(
            handle,
            Wavetable {
                samples: [generation as f32; 8],
                _probe: log.probe(generation, DROP_WAVETABLE),
            },
        );
        Owned::new(
            handle,
            EngineProgram {
                generation,
                mark: self.mark,
                nodes: nodes.into_boxed_slice(),
                voices,
                wavetable,
                _probe: log.probe(generation, DROP_PROGRAM),
            },
        )
    }
}

/// Copies voice state for modules whose id and kind both survive.
///
/// New modules keep the zero state from [`Patch::compile`]. Removed modules
/// are left behind in `old` and fade out with it. Nothing is allocated.
pub(crate) fn migrate(new: &mut EngineProgram, old: &EngineProgram) {
    for new_node in new.nodes.iter() {
        let Some(old_node) = old
            .nodes
            .iter()
            .find(|node| node.id == new_node.id && node.kind == new_node.kind)
        else {
            continue;
        };
        for voice in 0..VOICES {
            let src = old_node.state_index as usize + voice;
            let dst = new_node.state_index as usize + voice;
            new.voices[dst] = old.voices[src];
        }
    }
}
