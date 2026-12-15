// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The CLAP shell.
//!
//! One instrument, exported as a cdylib through the `clap_entry` symbol.
//! The id and the feature list are [`identity::CLAP_ID`] and
//! [`identity::CLAP_FEATURES`]. This module does not keep a second copy.
//! The audio callback writes silence and tells the host it may sleep.
//! A note is accepted and does not make sound. The sine engine is not
//! called from here.
//!
//! VST3, Audio Unit and the standalone app are a later projection of this
//! same CLAP. They are not built here.
//!
//! # Real-time safety
//!
//! [`SilentAudio::process`] does not allocate or lock. It writes `0.0`
//! into output buffers the host already provided, and it does not read
//! the event list. Building the descriptor allocates the feature strings.
//! That runs on the main thread, when the entry is loaded.
//!
//! [`identity::CLAP_ID`]: crate::identity::CLAP_ID
//! [`identity::CLAP_FEATURES`]: crate::identity::CLAP_FEATURES

use std::ffi::CString;

use clack_extensions::audio_ports::{
    AudioPortFlags, AudioPortInfo, AudioPortInfoWriter, AudioPortType, PluginAudioPorts,
    PluginAudioPortsImpl,
};
use clack_extensions::note_ports::{
    NoteDialect, NoteDialects, NotePortInfo, NotePortInfoWriter, PluginNotePorts,
    PluginNotePortsImpl,
};
use clack_plugin::prelude::*;
use clack_plugin::process::audio::OutputChannels;

use crate::identity;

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
    type AudioProcessor<'a> = SilentAudio;
    type Shared<'a> = ();
    type MainThread<'a> = MainThread;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&()>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>();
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

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<(), PluginError> {
        Ok(())
    }

    fn new_main_thread<'a>(
        _host: HostMainThreadHandle<'a>,
        _shared: &'a (),
    ) -> Result<MainThread, PluginError> {
        Ok(MainThread)
    }
}

/// Main-thread half of the shell.
///
/// It reports one stereo output and one note input. It holds no audio state.
pub struct MainThread;

impl PluginMainThread<'_, ()> for MainThread {}

impl PluginAudioPortsImpl for MainThread {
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

impl PluginNotePortsImpl for MainThread {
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

/// Audio-thread half of the shell.
///
/// It has no voices and no parameters. Every block is silence.
pub struct SilentAudio;

impl<'a> PluginAudioProcessor<'a, (), MainThread> for SilentAudio {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main: &MainThread,
        _shared: &'a (),
        _audio: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self)
    }

    fn process(
        &mut self,
        _process: Process<'_>,
        mut audio: Audio<'_>,
        _events: Events<'_>,
    ) -> Result<ProcessStatus, PluginError> {
        write_silence(&mut audio)?;
        // Nothing is sounding and there is no tail, so the host may sleep
        // the plugin until the next event. The buffer for this block is
        // still silence.
        Ok(ProcessStatus::Sleep)
    }
}

/// Writes `0.0` into every output channel the host provided.
///
/// # Real-time safety
///
/// Does not allocate or lock. An invalid buffer becomes a
/// [`PluginError::Message`], which does not allocate either.
fn write_silence(audio: &mut Audio<'_>) -> Result<(), PluginError> {
    let count = audio.output_port_count();
    for index in 0..count {
        let Some(mut port) = audio.output_port(index) else {
            continue;
        };
        match port
            .channels()
            .map_err(|_| PluginError::Message("the host passed an invalid audio buffer"))?
        {
            SampleType::F32(mut channels) => fill_silence(&mut channels, 0.0),
            SampleType::F64(mut channels) => fill_silence(&mut channels, 0.0),
            SampleType::Both(mut narrow, mut wide) => {
                fill_silence(&mut narrow, 0.0);
                fill_silence(&mut wide, 0.0);
            }
        }
    }
    Ok(())
}

fn fill_silence<S: Copy>(channels: &mut OutputChannels<'_, S>, silence: S) {
    let count = channels.channel_count();
    for index in 0..count {
        if let Some(buffer) = channels.channel_mut(index) {
            buffer.fill(silence);
        }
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
