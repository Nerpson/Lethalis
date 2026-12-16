// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Sine spike on clack 0.2.0.
//!
//! CLAP only. VST3, standalone and the AUv2 route are clap-wrapper around
//! this `.clap`. The id `com.nerpson.lethalis.spike.clack` is throwaway.

mod gui;

use clack_extensions::audio_ports::*;
use clack_extensions::clap_wrapper::vst3::{PluginAsVST3, SupportedNoteExpressions};
use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui, PluginGuiImpl};
use clack_extensions::note_ports::*;
use clack_extensions::params::*;
use clack_extensions::state::{PluginState, PluginStateImpl};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

/// Set from the in-process rename test. The validator-facing `.clap` never
/// sets it, so a host scan sees a stable name.
pub static RENAME_GAIN: AtomicBool = AtomicBool::new(false);

const GAIN_ID: ClapId = ClapId::new(1);
const DEFAULT_GAIN: f32 = 0.25;
const MAX_VOICES: usize = 8;
const STATE_MAGIC: &[u8; 4] = b"LSN1";

pub struct SinePlugin;

impl Plugin for SinePlugin {
    type AudioProcessor<'a> = SineAudio<'a>;
    type Shared<'a> = SineShared<'a>;
    type MainThread<'a> = SineMain<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&SineShared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>()
            .register::<PluginAsVST3>();
    }
}

impl DefaultPluginFactory for SinePlugin {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::*;
        PluginDescriptor::new("com.nerpson.lethalis.spike.clack", "Lethalis Spike Clack")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(_host: HostSharedHandle<'_>) -> Result<Self::Shared<'_>, PluginError> {
        Ok(SineShared {
            gain: AtomicF32::new(DEFAULT_GAIN),
            name: Mutex::new("Gain".to_string()),
            label: Mutex::new("—".to_string()),
            _host: std::marker::PhantomData,
        })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Self::Shared<'a>,
    ) -> Result<Self::MainThread<'a>, PluginError> {
        Ok(SineMain {
            host,
            shared,
            gui: gui::Gui::default(),
        })
    }
}

pub struct SineShared<'a> {
    gain: AtomicF32,
    name: Mutex<String>,
    label: Mutex<String>,
    _host: std::marker::PhantomData<&'a ()>,
}

impl<'a> PluginShared<'a> for SineShared<'a> {}

pub struct SineMain<'a> {
    host: HostMainThreadHandle<'a>,
    shared: &'a SineShared<'a>,
    gui: gui::Gui,
}

impl<'a> PluginMainThread<'a, SineShared<'a>> for SineMain<'a> {
    fn on_main_thread(&self) {
        if RENAME_GAIN.swap(false, Ordering::AcqRel) {
            *self.shared.name.lock().expect("name lock") = "Osc 1 · Wavetable Pos".to_string();
            if let Some(params) = self.host.get_extension::<HostParams>() {
                params.rescan(&self.host, ParamRescanFlags::INFO);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    key: u8,
    tuning: f32,
    velocity: f32,
    phase: f32,
}

impl Voice {
    const fn idle() -> Self {
        Self {
            active: false,
            key: 0,
            tuning: 0.0,
            velocity: 0.0,
            phase: 0.0,
        }
    }
}

pub struct SineAudio<'a> {
    shared: &'a SineShared<'a>,
    sample_rate: f32,
    voices: [Voice; MAX_VOICES],
}

impl<'a> SineAudio<'a> {
    fn note_on(&mut self, key: u8, velocity: f32) {
        let index = self
            .voices
            .iter()
            .position(|voice| !voice.active)
            .unwrap_or(0);
        self.voices[index] = Voice {
            active: true,
            key,
            tuning: 0.0,
            velocity,
            phase: 0.0,
        };
    }

    fn note_off(&mut self, key: u8) {
        for voice in &mut self.voices {
            if voice.active && voice.key == key {
                voice.active = false;
            }
        }
    }

    fn handle(&mut self, event: &UnknownEvent) {
        match event.as_core_event() {
            Some(CoreEventSpace::ParamValue(event)) if event.param_id() == Some(GAIN_ID) => {
                self.shared
                    .gain
                    .store((event.value() as f32).clamp(0.0, 1.0));
            }
            Some(CoreEventSpace::NoteOn(event)) => {
                if let Some(key) = midi_key(event.key()) {
                    self.note_on(key, event.velocity() as f32);
                }
            }
            Some(CoreEventSpace::NoteOff(event)) => {
                if let Some(key) = midi_key(event.key()) {
                    self.note_off(key);
                }
            }
            Some(CoreEventSpace::NoteExpression(event)) => {
                if event.expression_type()
                    == Some(clack_plugin::events::event_types::NoteExpressionType::Tuning)
                {
                    if let Some(key) = midi_key(event.key()) {
                        let tuning = event.value() as f32;
                        for voice in &mut self.voices {
                            if voice.active && voice.key == key {
                                voice.tuning = tuning;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn render(&mut self) -> f32 {
        let gain = self.shared.gain.load();
        let mut sample = 0.0;
        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let freq = 440.0 * 2.0_f32.powf((f32::from(voice.key) - 69.0 + voice.tuning) / 12.0);
            voice.phase += freq / self.sample_rate;
            if voice.phase >= 1.0 {
                voice.phase -= 1.0;
            }
            sample += (voice.phase * std::f32::consts::TAU).sin() * voice.velocity;
        }
        sample * gain
    }
}

impl<'a> PluginAudioProcessor<'a, SineShared<'a>, SineMain<'a>> for SineAudio<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main: &SineMain<'a>,
        shared: &'a SineShared<'a>,
        audio: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self {
            shared,
            sample_rate: audio.sample_rate as f32,
            voices: [Voice::idle(); MAX_VOICES],
        })
    }

    fn process(
        &mut self,
        _process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        let mut output = audio
            .output_port(0)
            .ok_or(PluginError::Message("missing output"))?;
        let frames = output.frames_count() as usize;
        let mut channels = output
            .channels()?
            .into_f32()
            .ok_or(PluginError::Message("expected f32"))?;

        for batch in events.input.batch() {
            for event in batch.events() {
                self.handle(event);
            }
            let start = batch.first_sample();
            let end = batch.next_batch_first_sample().unwrap_or(frames);
            for i in start..end {
                let sample = self.render();
                for channel in 0..channels.channel_count() {
                    if let Some(buffer) = channels.channel_mut(channel) {
                        buffer[i] = sample;
                    }
                }
            }
        }

        let _ = frames;
        Ok(ProcessStatus::Continue)
    }
}

impl PluginAudioPortsImpl for SineMain<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input {
            0
        } else {
            1
        }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if !is_input && index == 0 {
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
}

impl PluginNotePortsImpl for SineMain<'_> {
    fn count(&self, is_input: bool) -> u32 {
        if is_input {
            1
        } else {
            0
        }
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if is_input && index == 0 {
            writer.set(&NotePortInfo {
                id: ClapId::new(0),
                name: b"notes",
                preferred_dialect: Some(NoteDialect::Clap),
                supported_dialects: NoteDialects::CLAP,
            });
        }
    }
}

impl PluginMainThreadParams for SineMain<'_> {
    fn count(&self) -> u32 {
        1
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        if param_index != 0 {
            return;
        }
        let name = self.shared.name.lock().expect("name lock");
        info.set(&ParamInfo {
            id: GAIN_ID,
            flags: ParamInfoFlags::IS_AUTOMATABLE,
            cookie: Default::default(),
            name: name.as_bytes(),
            module: b"",
            min_value: 0.0,
            max_value: 1.0,
            default_value: f64::from(DEFAULT_GAIN),
        });
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        (param_id == GAIN_ID).then(|| f64::from(self.shared.gain.load()))
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        if param_id == GAIN_ID {
            write!(writer, "{value:.3}")
        } else {
            Err(std::fmt::Error)
        }
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        if param_id != GAIN_ID {
            return None;
        }
        text.to_str().ok()?.trim().parse().ok()
    }

    fn flush(&self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            if let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event() {
                if event.param_id() == Some(GAIN_ID) {
                    self.shared
                        .gain
                        .store((event.value() as f32).clamp(0.0, 1.0));
                }
            }
        }
    }
}

impl PluginAudioProcessorParams for SineAudio<'_> {
    fn flush(&mut self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            self.handle(event);
        }
    }
}

impl PluginStateImpl for SineMain<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        let label = self.shared.label.lock().expect("label lock");
        let bytes = label.as_bytes();
        output.write_all(STATE_MAGIC)?;
        output.write_all(&self.shared.gain.load().to_le_bytes())?;
        output.write_all(&(bytes.len() as u32).to_le_bytes())?;
        output.write_all(bytes)?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut magic = [0u8; 4];
        input.read_exact(&mut magic)?;
        if &magic != STATE_MAGIC {
            return Err(PluginError::Message("bad state magic"));
        }
        let mut gain = [0u8; 4];
        input.read_exact(&mut gain)?;
        self.shared
            .gain
            .store(f32::from_le_bytes(gain).clamp(0.0, 1.0));
        let mut len = [0u8; 4];
        input.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len) as usize;
        if len > 1024 {
            return Err(PluginError::Message("label too long"));
        }
        let mut bytes = vec![0u8; len];
        input.read_exact(&mut bytes)?;
        let text = String::from_utf8(bytes).map_err(|_| PluginError::Message("label utf-8"))?;
        *self.shared.label.lock().expect("label lock") = text;
        Ok(())
    }
}

impl clack_extensions::clap_wrapper::vst3::PluginAsVST3Impl for SineMain<'_> {
    fn num_midi_channels(&self, _note_port: u32) -> u32 {
        16
    }

    fn supported_note_expressions(&self) -> SupportedNoteExpressions {
        SupportedNoteExpressions::all()
    }
}

fn midi_key(key: clack_plugin::events::Match<u16>) -> Option<u8> {
    let value = *key.as_specific()?;
    u8::try_from(value).ok().filter(|key| *key < 128)
}

/// Window system this spike can parent. Linux is X11. Other hosts have no
/// editor here, so they advertise none instead of an API they cannot open.
fn host_gui_api() -> Option<GuiApiType<'static>> {
    #[cfg(target_os = "linux")]
    {
        return Some(GuiApiType::X11);
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

impl PluginGuiImpl for SineMain<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        host_gui_api()
            .is_some_and(|api| !configuration.is_floating && configuration.api_type == api)
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        host_gui_api().map(|api_type| GuiConfiguration {
            api_type,
            is_floating: false,
        })
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        if self.is_api_supported(configuration) {
            Ok(())
        } else {
            Err(PluginError::Message("only embedded X11"))
        }
    }

    fn destroy(&self) {
        self.gui.close();
    }

    fn set_scale(&self, _scale: f64) -> Result<(), PluginError> {
        Ok(())
    }

    fn get_size(&self) -> Option<GuiSize> {
        Some(GuiSize {
            width: gui::WIDTH,
            height: gui::HEIGHT,
        })
    }

    fn can_resize(&self) -> bool {
        false
    }

    fn adjust_size(&self, _size: GuiSize) -> Option<GuiSize> {
        self.get_size()
    }

    fn set_size(&self, _size: GuiSize) -> Result<(), PluginError> {
        Ok(())
    }

    fn set_parent(&self, window: clack_extensions::gui::Window) -> Result<(), PluginError> {
        #[cfg(target_os = "linux")]
        {
            let parent = window
                .as_x11_handle()
                .ok_or(PluginError::Message("parent is not X11"))?;
            return self.gui.open(parent);
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = window;
            Err(PluginError::Message("no editor on this host"))
        }
    }

    fn set_transient(&self, _window: clack_extensions::gui::Window) -> Result<(), PluginError> {
        Err(PluginError::Message("embedded only"))
    }

    fn show(&self) -> Result<(), PluginError> {
        self.gui.map(true);
        Ok(())
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.gui.map(false);
        Ok(())
    }
}

struct AtomicF32(AtomicU32);

impl AtomicF32 {
    fn new(value: f32) -> Self {
        Self(AtomicU32::new(value.to_bits()))
    }

    fn store(&self, value: f32) {
        self.0.store(value.to_bits(), Ordering::Relaxed);
    }

    fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

clack_export_entry!(SinglePluginEntry<SinePlugin>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_gui_api_is_x11_only_on_linux() {
        let api = host_gui_api();
        if cfg!(target_os = "linux") {
            assert_eq!(api, Some(GuiApiType::X11));
        } else {
            assert_eq!(api, None);
        }
    }

    use clack_extensions::params::{HostParams, ParamClearFlags, ParamInfoBuffer, PluginParams};
    use clack_extensions::state::PluginState;
    use clack_host::prelude::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    struct RenameHost;
    struct RenameShared;
    struct RenameMain {
        flags: Arc<AtomicU32>,
    }
    struct RenameAudio;

    impl SharedHandler<'_> for RenameShared {
        fn request_restart(&self) {}
        fn request_process(&self) {}
        fn request_callback(&self) {}
    }
    impl HostParamsImplShared for RenameShared {
        fn request_flush(&self) {}
    }
    impl MainThreadHandler<'_> for RenameMain {}
    impl HostParamsImplMainThread for RenameMain {
        fn rescan(&self, flags: ParamRescanFlags) {
            self.flags.store(flags.bits(), Ordering::SeqCst);
        }
        fn clear(&self, _id: ClapId, _flags: ParamClearFlags) {}
    }
    impl AudioProcessorHandler<'_> for RenameAudio {}
    impl HostHandlers for RenameHost {
        type Shared<'a> = RenameShared;
        type MainThread<'a> = RenameMain;
        type AudioProcessor<'a> = RenameAudio;

        fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
            builder.register::<HostParams>();
        }
    }

    fn param_name(instance: &mut PluginInstance<RenameHost>) -> String {
        let handle = instance.plugin_handle();
        let params = handle.get_extension::<PluginParams>().expect("params");
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&handle, 0, &mut buffer).expect("param 0");
        String::from_utf8_lossy(info.name)
            .trim_end_matches('\0')
            .to_string()
    }

    #[test]
    fn live_rename_notifies_the_host_with_rescan_info() {
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<SinePlugin>>(
            c"/tmp/lethalis-spike-clack.clap",
        )
        .expect("entry");
        let host = HostInfo::new(
            "Lethalis spike",
            "Nerpson",
            "https://gitlab.com/Nerpson/lethalis",
            "0.0.0",
        )
        .unwrap();
        let flags = Arc::new(AtomicU32::new(0));
        let flags_for_host = Arc::clone(&flags);
        let mut instance = PluginInstance::<RenameHost>::new(
            |_| RenameShared,
            move |_| RenameMain {
                flags: Arc::clone(&flags_for_host),
            },
            &entry,
            c"com.nerpson.lethalis.spike.clack",
            &host,
        )
        .expect("instance");

        assert_eq!(param_name(&mut instance), "Gain");
        RENAME_GAIN.store(true, Ordering::SeqCst);
        instance.call_on_main_thread_callback();
        assert_eq!(param_name(&mut instance), "Osc 1 · Wavetable Pos");
        assert_eq!(
            flags.load(Ordering::SeqCst) & ParamRescanFlags::INFO.bits(),
            ParamRescanFlags::INFO.bits()
        );
        // Leave the process-wide flag clear for any later test in this binary.
        RENAME_GAIN.store(false, Ordering::SeqCst);
    }

    #[test]
    fn state_round_trips_gain_and_label() {
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<SinePlugin>>(
            c"/tmp/lethalis-spike-clack.clap",
        )
        .expect("entry");
        let host = HostInfo::new(
            "Lethalis spike",
            "Nerpson",
            "https://gitlab.com/Nerpson/lethalis",
            "0.0.0",
        )
        .unwrap();
        let mut instance = PluginInstance::<()>::new(
            |_| (),
            |_| (),
            &entry,
            c"com.nerpson.lethalis.spike.clack",
            &host,
        )
        .expect("instance");
        let mut handle = instance.plugin_handle();
        let state = handle.get_extension::<PluginState>().expect("state");
        let mut blob = Vec::new();
        state.save(&mut handle, &mut blob).expect("save");
        assert!(blob.windows(4).any(|window| window == b"LSN1"));
        // Patch the label and confirm load applies it rather than ignoring the tail.
        let label_at = 8;
        let new_label = "Osc 1 · Wavetable Pos".as_bytes();
        blob.truncate(label_at);
        blob.extend_from_slice(&(new_label.len() as u32).to_le_bytes());
        blob.extend_from_slice(new_label);
        state.load(&mut handle, &mut blob.as_slice()).expect("load");
        let mut again = Vec::new();
        state.save(&mut handle, &mut again).expect("save again");
        assert!(again
            .windows(new_label.len())
            .any(|window| window == new_label));
    }
}
