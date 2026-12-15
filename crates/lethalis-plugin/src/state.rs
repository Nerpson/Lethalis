// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! CLAP state, which is schema v0 for the gain.
//!
//! `save` and `load` run on the main thread. [`SineRenderer::load`] parses
//! the blob. The audio callback does not.

use std::io::{Read, Write};

use clack_extensions::state::PluginStateImpl;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use lethalis_engine::SineRenderer;
use lethalis_host::{Gain, GainChange, Host, NoteEvent, NoteOff, NoteOn, VoiceCount};

use crate::shell::MainThread;

impl PluginStateImpl for MainThread<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let (renderer, _voices) = SineRenderer::new();
        let host = GainHost {
            shared: self.shared(),
        };
        let bytes = renderer.save(&host);
        output
            .write_all(&bytes)
            .map_err(|_| PluginError::Message("state save failed"))
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        input
            .read_to_end(&mut bytes)
            .map_err(|_| PluginError::Message("state load failed"))?;
        let (renderer, _voices) = SineRenderer::new();
        let mut host = GainHost {
            shared: self.shared(),
        };
        // Parsing happens here, on the main thread. The live engine copies
        // this base into its atomic at the start of the next block.
        renderer
            .load(&mut host, &bytes)
            .map_err(|_| PluginError::Message("state is not schema v0"))
    }
}

/// Host view that only carries the shared gain base.
///
/// [`SineRenderer::save`] reads [`Host::gain`]. [`SineRenderer::load`] writes
/// it. The note lists stay empty because those calls do not render.
struct GainHost<'a> {
    shared: &'a crate::shared::ShellShared,
}

#[allow(clippy::unused_self)]
impl Host for GainHost<'_> {
    fn note_on(&mut self, _event: NoteOn) {}

    fn note_off(&mut self, _event: NoteOff) {}

    fn notes(&self) -> &[NoteEvent] {
        &[]
    }

    fn set_gain(&mut self, gain: Gain) {
        self.shared.set_gain(gain);
    }

    fn gain(&self) -> Gain {
        self.shared.gain()
    }

    fn change_gain(&mut self, _change: GainChange) {}

    fn gain_changes(&self) -> &[GainChange] {
        &[]
    }

    fn set_state(&mut self, _bytes: &[u8]) {}

    fn state(&self) -> &[u8] {
        b""
    }

    fn publish_voice_count(&mut self, count: VoiceCount) {
        self.shared.set_voice_count(count);
    }

    fn voice_count(&self) -> VoiceCount {
        self.shared.voice_count()
    }

    fn clear_block(&mut self) {}
}
