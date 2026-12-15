// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The CLAP shell.
//!
//! One instrument, exported as a cdylib through the `clap_entry` symbol.
//! The id and the feature list are [`identity::CLAP_ID`] and
//! [`identity::CLAP_FEATURES`]. This module does not keep a second copy.
//! The audio callback is the host for the sine engine. Notes and the gain
//! reach [`lethalis_engine::SineRenderer`]. A note sounds. Sample-accurate
//! gain is stored back onto the host base and the engine atomic when the
//! block ends, because `process` does not do that itself. State bytes are
//! schema v0 and are parsed on the main thread. The main thread also
//! parents the iced editor through [`crate::gui`].
//!
//! VST3 and the standalone app are a projection of this CLAP, built outside
//! this crate by `cargo xtask wrap`. Audio Unit is not built here.
//!
//! # Real-time safety
//!
//! [`crate::audio::Processor::process`] does not allocate or lock. The
//! event queues and the interleaved buffer are reserved when the plugin
//! activates. Building the descriptor allocates the feature strings, on
//! the main thread, when the entry is loaded. `save` and `load` allocate
//! and run on the main thread.
//!
//! [`identity::CLAP_ID`]: crate::identity::CLAP_ID
//! [`identity::CLAP_FEATURES`]: crate::identity::CLAP_FEATURES

use std::ffi::CString;

use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
    PluginAudioPortsImpl,
};
use clack_extensions::gui::PluginGui;
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts,
    PluginNotePortsImpl,
};
use clack_extensions::params::PluginParams;
use clack_extensions::state::PluginState;
use clack_plugin::prelude::*;

use crate::audio::Processor;
use crate::identity;
use crate::shared::ShellShared;

/// The CLAP instrument.
///
/// A host instantiates it with the id in [`identity::CLAP_ID`]. The
/// in-process test does the same through [`SinglePluginEntry`].
///
/// # Examples
///
/// ```
/// use clack_host::prelude::PluginEntry;
/// use clack_plugin::prelude::SinglePluginEntry;
/// use lethalis_plugin::LethalisPlugin;
///
/// let entry = PluginEntry::load_from_clack::<SinglePluginEntry<LethalisPlugin>>(
///     c"Lethalis.clap",
/// )
/// .expect("entry");
/// let factory = entry.get_plugin_factory().expect("factory");
/// let id = factory
///     .plugin_descriptor(0)
///     .expect("descriptor")
///     .id()
///     .expect("id");
/// assert_eq!(
///     id.to_str().expect("utf-8"),
///     lethalis_plugin::identity::CLAP_ID
/// );
/// ```
///
/// [`identity::CLAP_ID`]: crate::identity::CLAP_ID
/// [`SinglePluginEntry`]: clack_plugin::entry::SinglePluginEntry
pub struct LethalisPlugin;

impl Plugin for LethalisPlugin {
    type AudioProcessor<'a> = Processor<'a>;
    type Shared<'a> = ShellShared;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&ShellShared>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>();
    }
}

impl DefaultPluginFactory for LethalisPlugin {
    fn get_descriptor() -> PluginDescriptor {
        let features = feature_strings();
        PluginDescriptor::new(identity::CLAP_ID, identity::PRODUCT_NAME)
            .with_vendor(identity::VENDOR_NAME)
            .with_url("https://gitlab.com/Nerpson/lethalis")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Software synthesizer.")
            .with_features(features.iter().map(CString::as_c_str))
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<ShellShared, PluginError> {
        Ok(ShellShared::new())
    }

    fn new_main_thread<'a>(
        _host: HostMainThreadHandle<'a>,
        shared: &'a ShellShared,
    ) -> Result<MainThread<'a>, PluginError> {
        Ok(MainThread {
            shared,
            gui: crate::gui::Session::new(),
        })
    }
}

/// Main-thread half of the shell.
///
/// It reports the ports, the gain parameter, schema v0 state, and the
/// editor window. The sine runs on [`Processor`].
pub struct MainThread<'a> {
    shared: &'a ShellShared,
    pub(crate) gui: crate::gui::Session,
}

impl MainThread<'_> {
    pub(crate) fn shared(&self) -> &ShellShared {
        self.shared
    }
}

impl<'a> PluginMainThread<'a, ShellShared> for MainThread<'a> {}

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        // One main output. There is no audio input.
        u32::from(!is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if is_input || index != 0 {
            return;
        }
        writer.set(&AudioPortInfo {
            id: ClapId::new(0),
            name: b"main",
            channel_count: 2,
            flags: AudioPortFlags::IS_MAIN,
            port_type: Some(AudioPortType::STEREO),
            in_place_pair: None,
        });
    }
}

impl PluginNotePortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        // One note input. The shell does not emit notes.
        u32::from(is_input)
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if !is_input || index != 0 {
            return;
        }
        writer.set(&NotePortInfo {
            id: ClapId::new(0),
            name: b"notes",
            preferred_dialect: Some(NoteDialect::Clap),
            supported_dialects: NoteDialects::CLAP,
        });
    }
}

/// Feature strings for the descriptor, in [`identity::CLAP_FEATURES`] order.
///
/// # Real-time safety
///
/// Allocates. Called from [`DefaultPluginFactory::get_descriptor`], which
/// runs on the main thread when the entry loads.
///
/// [`identity::CLAP_FEATURES`]: crate::identity::CLAP_FEATURES
fn feature_strings() -> Vec<CString> {
    identity::CLAP_FEATURES
        .iter()
        .map(|feature| CString::new(*feature).expect("a CLAP feature has no interior nul"))
        .collect()
}

clack_export_entry!(SinglePluginEntry<LethalisPlugin>);
