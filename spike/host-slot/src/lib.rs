// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Host-slot pool on clack.
//!
//! Sixteen macros (ids 1..=16) and 512 slots (ids `0x10000 + n`). Binding
//! changes the display name and the value text, then asks the host to rescan
//! with `INFO | TEXT`. Ids and values stay where they are, including across
//! an open gesture. Throwaway id: `com.nerpson.lethalis.spike.host-slots`.

mod gui;
mod pool;

use clack_extensions::audio_ports::*;
use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui, PluginGuiImpl};
use clack_extensions::params::*;
use clack_extensions::state::{PluginState, PluginStateImpl};
use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::host::HostSharedHandle;
use clack_plugin::prelude::*;
use clack_plugin::stream::{InputStream, OutputStream};
use pool::{Pool, MACRO_COUNT, PARAM_COUNT};
use std::ffi::CStr;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gui::{CMD_BIND_ALL, CMD_BIND_OSC, CMD_REBIND_FILTER, CMD_UNBIND};

pub struct SlotPlugin;

impl Plugin for SlotPlugin {
    type AudioProcessor<'a> = SlotAudio<'a>;
    type Shared<'a> = SlotShared<'a>;
    type MainThread<'a> = SlotMain<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&SlotShared<'_>>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginGui>();
    }
}

impl DefaultPluginFactory for SlotPlugin {
    fn get_descriptor() -> PluginDescriptor {
        use clack_plugin::plugin::features::*;
        PluginDescriptor::new(
            "com.nerpson.lethalis.spike.host-slots",
            "Lethalis Host Slots",
        )
        .with_features([AUDIO_EFFECT, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Self::Shared<'_>, PluginError> {
        Ok(SlotShared {
            pool: Pool::new(),
            pending: Arc::new(AtomicU32::new(0)),
            // Safety: the watcher is stopped and joined from `SlotMain`'s drop,
            // which runs before this shared state and the host pointer do.
            host: unsafe {
                std::mem::transmute::<HostSharedHandle<'_>, HostSharedHandle<'static>>(host)
            },
            stop: Arc::new(AtomicBool::new(false)),
            _life: std::marker::PhantomData,
        })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Self::Shared<'a>,
    ) -> Result<Self::MainThread<'a>, PluginError> {
        let pending = Arc::clone(&shared.pending);
        let stop = Arc::clone(&shared.stop);
        let callback_host = shared.host;
        let watcher = std::thread::Builder::new()
            .name("lethalis-slot-cmd".into())
            .spawn(move || watch_commands(pending, callback_host, stop))
            .map_err(|_| PluginError::Message("command thread"))?;
        Ok(SlotMain {
            host,
            shared,
            gui: gui::Gui::default(),
            watcher: Some(watcher),
        })
    }
}

pub struct SlotShared<'a> {
    pool: Pool,
    pending: Arc<AtomicU32>,
    host: HostSharedHandle<'static>,
    stop: Arc<AtomicBool>,
    _life: std::marker::PhantomData<&'a ()>,
}

impl<'a> PluginShared<'a> for SlotShared<'a> {}

pub struct SlotMain<'a> {
    host: HostMainThreadHandle<'a>,
    shared: &'a SlotShared<'a>,
    gui: gui::Gui,
    watcher: Option<std::thread::JoinHandle<()>>,
}

impl Drop for SlotMain<'_> {
    fn drop(&mut self) {
        self.gui.close();
        self.shared.stop.store(true, Ordering::Release);
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}

impl<'a> PluginMainThread<'a, SlotShared<'a>> for SlotMain<'a> {
    fn on_main_thread(&self) {
        let from_test = TEST_COMMAND.swap(0, Ordering::AcqRel);
        let from_gui = self.shared.pending.swap(0, Ordering::AcqRel);
        let command = if from_test != 0 { from_test } else { from_gui };
        if command != 0 {
            self.apply(command);
        }
    }
}

impl SlotMain<'_> {
    fn apply(&self, command: u32) {
        let pool = &self.shared.pool;
        match command {
            CMD_BIND_OSC => pool.bind_catalog(0, 1),
            CMD_REBIND_FILTER => pool.bind_catalog(0, 2),
            CMD_UNBIND => pool.unbind(0),
            CMD_BIND_ALL => pool.bind_all_unique(),
            _ => return,
        }
        note(&format!(
            "pid {} apply {command} name={} gesture={}",
            std::process::id(),
            pool.name_of(MACRO_COUNT),
            pool.gesture(MACRO_COUNT)
        ));
        self.rescan();
    }

    fn rescan(&self) {
        if let Some(params) = self.host.get_extension::<HostParams>() {
            params.rescan(
                &self.host,
                ParamRescanFlags::INFO | ParamRescanFlags::TEXT,
            );
            note("rescan INFO|TEXT sent");
        } else {
            note("rescan skipped, host has no params extension");
        }
    }
}

pub struct SlotAudio<'a> {
    shared: &'a SlotShared<'a>,
}

impl<'a> PluginAudioProcessor<'a, SlotShared<'a>, SlotMain<'a>> for SlotAudio<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main: &SlotMain<'a>,
        shared: &'a SlotShared<'a>,
        _audio: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        Ok(Self { shared })
    }

    fn process(
        &mut self,
        _process: Process,
        mut audio: Audio,
        events: Events,
    ) -> Result<ProcessStatus, PluginError> {
        self.handle_events(&events);
        let gain = self.shared.pool.value(0);
        if let Some(mut port) = audio.output_port(0) {
            if let Ok(mut channels) = port.channels() {
                if let Some(mut channels) = channels.into_f32() {
                    let frames = channels.frames_count() as usize;
                    for channel in 0..channels.channel_count() {
                        if let Some(buffer) = channels.channel_mut(channel) {
                            for sample in buffer.iter_mut().take(frames) {
                                *sample *= gain;
                            }
                        }
                    }
                }
            }
        }
        Ok(ProcessStatus::Continue)
    }
}

impl SlotAudio<'_> {
    fn handle_events(&self, events: &Events) {
        for event in events.input {
            self.handle(event);
        }
    }

    fn handle(&self, event: &UnknownEvent) {
        let pool = &self.shared.pool;
        match event.as_core_event() {
            Some(CoreEventSpace::ParamValue(event)) => {
                if let Some(index) = event.param_id().map(|id| id.get()).and_then(Pool::index_of) {
                    pool.set_value(index, event.value() as f32);
                    if index == MACRO_COUNT {
                        note(&format!("slot1 value {}", pool.value(index)));
                    }
                }
            }
            Some(CoreEventSpace::ParamGestureBegin(event)) => {
                if let Some(index) = event.param_id().map(|id| id.get()).and_then(Pool::index_of) {
                    pool.set_gesture(index, true);
                    if index == MACRO_COUNT {
                        note("slot1 gesture begin");
                    }
                }
            }
            Some(CoreEventSpace::ParamGestureEnd(event)) => {
                if let Some(index) = event.param_id().map(|id| id.get()).and_then(Pool::index_of) {
                    pool.set_gesture(index, false);
                    if index == MACRO_COUNT {
                        note("slot1 gesture end");
                    }
                }
            }
            _ => {}
        }
    }
}

impl PluginAudioPortsImpl for SlotMain<'_> {
    fn count(&self, _is_input: bool) -> u32 {
        1
    }

    fn get(&self, index: u32, _is_input: bool, writer: &mut AudioPortInfoWriter) {
        if index == 0 {
            writer.set(&AudioPortInfo {
                id: ClapId::new(0),
                name: b"main",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: Some(ClapId::new(0)),
            });
        }
    }
}

impl PluginMainThreadParams for SlotMain<'_> {
    fn count(&self) -> u32 {
        PARAM_COUNT as u32
    }

    fn get_info(&self, param_index: u32, info: &mut ParamInfoWriter) {
        let Some(index) = usize::try_from(param_index).ok().filter(|index| *index < PARAM_COUNT) else {
            return;
        };
        let id = if index < MACRO_COUNT {
            Pool::macro_id(index)
        } else {
            Pool::slot_id(index - MACRO_COUNT)
        };
        let name = self.shared.pool.name_of(index);
        let module: &[u8] = if index < MACRO_COUNT { b"Macros" } else { b"Slots" };
        info.set(&ParamInfo {
            id: ClapId::new(id),
            flags: ParamInfoFlags::IS_AUTOMATABLE,
            cookie: Default::default(),
            name: name.as_bytes(),
            module,
            min_value: 0.0,
            max_value: 1.0,
            default_value: 0.0,
        });
    }

    fn get_value(&self, param_id: ClapId) -> Option<f64> {
        Pool::index_of(param_id.get()).map(|index| f64::from(self.shared.pool.value(index)))
    }

    fn value_to_text(
        &self,
        param_id: ClapId,
        value: f64,
        writer: &mut ParamDisplayWriter,
    ) -> std::fmt::Result {
        let index = Pool::index_of(param_id.get()).ok_or(std::fmt::Error)?;
        write!(writer, "{}", self.shared.pool.format_value(index, value))
    }

    fn text_to_value(&self, param_id: ClapId, text: &CStr) -> Option<f64> {
        let index = Pool::index_of(param_id.get())?;
        let text = text.to_str().ok()?;
        self.shared.pool.parse_value(index, text)
    }

    fn flush(&self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            if let Some(CoreEventSpace::ParamValue(event)) = event.as_core_event() {
                if let Some(index) = event.param_id().map(|id| id.get()).and_then(Pool::index_of) {
                    self.shared.pool.set_value(index, event.value() as f32);
                }
            }
        }
    }
}

impl PluginAudioProcessorParams for SlotAudio<'_> {
    fn flush(&mut self, input: &InputEvents, _output: &mut OutputEvents) {
        for event in input {
            self.handle(event);
        }
    }
}

impl PluginStateImpl for SlotMain<'_> {
    fn save(&self, output: &mut OutputStream) -> Result<(), PluginError> {
        output.write_all(&self.shared.pool.save())?;
        Ok(())
    }

    fn load(&self, input: &mut InputStream) -> Result<(), PluginError> {
        let mut bytes = Vec::new();
        input.read_to_end(&mut bytes)?;
        self.shared
            .pool
            .load(&bytes)
            .map_err(PluginError::Message)?;
        // Once now, and once after this call returns. Some hosts ignore a
        // title change raised from inside the state load itself.
        self.rescan();
        self.shared.pending.store(0, Ordering::Relaxed);
        self.host.request_callback();
        Ok(())
    }
}

impl PluginGuiImpl for SlotMain<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        !configuration.is_floating && configuration.api_type == GuiApiType::X11
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration {
            api_type: GuiApiType::X11,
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
        let parent = window
            .as_x11_handle()
            .ok_or(PluginError::Message("parent is not X11"))?;
        self.gui
            .open(parent, Arc::clone(&self.shared.pending), self.shared.host)
    }

    fn set_transient(&self, _window: clack_extensions::gui::Window) -> Result<(), PluginError> {
        Err(PluginError::Message("embedded only"))
    }

    fn show(&self) -> Result<(), PluginError> {
        Ok(())
    }

    fn hide(&self) -> Result<(), PluginError> {
        Ok(())
    }
}

fn note(line: &str) {
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/lethalis-host-slot.log")
    {
        let _ = writeln!(file, "{line}");
    }
}

fn watch_commands(pending: Arc<AtomicU32>, host: HostSharedHandle<'static>, stop: Arc<AtomicBool>) {
    let path = "/tmp/lethalis-host-slot.cmd";
    let mut seen = String::new();
    while !stop.load(Ordering::Acquire) {
        if let Ok(text) = std::fs::read_to_string(path) {
            let text = text.trim().to_string();
            if !text.is_empty() && text != seen {
                seen = text.clone();
                if let Some(command) = command_code(&text) {
                    note(&format!("command file {text} -> {command}"));
                    pending.store(command, Ordering::Release);
                    host.request_callback();
                }
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// In-process tests set this, then call `on_main_thread`. Hosts use the GUI
/// or `/tmp/lethalis-host-slot.cmd` instead.
pub static TEST_COMMAND: AtomicU32 = AtomicU32::new(0);

fn command_code(text: &str) -> Option<u32> {
    match text {
        "bind-osc" | "1" => Some(CMD_BIND_OSC),
        "rebind-filter" | "2" => Some(CMD_REBIND_FILTER),
        "unbind" | "3" => Some(CMD_UNBIND),
        "bind-all" | "4" => Some(CMD_BIND_ALL),
        _ => None,
    }
}

clack_export_entry!(SinglePluginEntry<SlotPlugin>);

#[cfg(test)]
mod tests {
    use super::*;
    use clack_extensions::params::{HostParams, ParamClearFlags, ParamInfoBuffer, PluginParams};
    use clack_extensions::state::PluginState as HostPluginState;
    use clack_host::events::event_types::{ParamGestureBeginEvent, ParamValueEvent};
    use clack_host::events::io::{EventBuffer, InputEvents, OutputEvents};
    use clack_host::prelude::*;
    use clack_host::process::audio_buffers::{
        AudioPortBuffer, AudioPortBufferType, AudioPorts, InputAudioBuffers,
    };
    use std::sync::atomic::AtomicU32 as HostFlags;

    struct ProbeHost;
    struct ProbeShared;
    struct ProbeMain {
        flags: Arc<HostFlags>,
    }
    struct ProbeAudio;

    impl SharedHandler<'_> for ProbeShared {
        fn request_restart(&self) {}
        fn request_process(&self) {}
        fn request_callback(&self) {}
    }
    impl HostParamsImplShared for ProbeShared {
        fn request_flush(&self) {}
    }
    impl MainThreadHandler<'_> for ProbeMain {}
    impl HostParamsImplMainThread for ProbeMain {
        fn rescan(&self, flags: ParamRescanFlags) {
            self.flags.fetch_or(flags.bits(), Ordering::SeqCst);
        }
        fn clear(&self, _id: ClapId, _flags: ParamClearFlags) {}
    }
    impl AudioProcessorHandler<'_> for ProbeAudio {}
    impl HostHandlers for ProbeHost {
        type Shared<'a> = ProbeShared;
        type MainThread<'a> = ProbeMain;
        type AudioProcessor<'a> = ProbeAudio;

        fn declare_extensions(builder: &mut HostExtensions<Self>, _shared: &Self::Shared<'_>) {
            builder.register::<HostParams>();
        }
    }

    fn open_plugin() -> (PluginInstance<ProbeHost>, Arc<HostFlags>) {
        let entry = PluginEntry::load_from_clack::<SinglePluginEntry<SlotPlugin>>(
            c"/tmp/lethalis-host-slots.clap",
        )
        .unwrap();
        let host = HostInfo::new(
            "Lethalis spike",
            "Nerpson",
            "https://gitlab.com/Nerpson/lethalis",
            "0.0.0",
        )
        .unwrap();
        let flags = Arc::new(HostFlags::new(0));
        let flags_for_host = Arc::clone(&flags);
        let instance = PluginInstance::<ProbeHost>::new(
            |_| ProbeShared,
            move |_| ProbeMain {
                flags: Arc::clone(&flags_for_host),
            },
            &entry,
            c"com.nerpson.lethalis.spike.host-slots",
            &host,
        )
        .unwrap();
        (instance, flags)
    }

    fn info_at(instance: &mut PluginInstance<ProbeHost>, index: u32) -> (u32, String) {
        let mut handle = instance.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let mut buffer = ParamInfoBuffer::new();
        let info = params.get_info(&handle, index, &mut buffer).unwrap();
        let name = String::from_utf8_lossy(info.name)
            .trim_end_matches('\0')
            .to_string();
        (info.id.get(), name)
    }

    #[test]
    fn ids_are_stable_and_the_pool_starts_unbound() {
        let (mut instance, _) = open_plugin();
        let handle = instance.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        assert_eq!(params.count(&handle), PARAM_COUNT as u32);
        drop(handle);
        let (macro_id, macro_name) = info_at(&mut instance, 0);
        assert_eq!((macro_id, macro_name.as_str()), (1, "Macro 1"));
        let (last_macro, last_macro_name) = info_at(&mut instance, 15);
        assert_eq!((last_macro, last_macro_name.as_str()), (16, "Macro 16"));
        let (slot_id, slot_name) = info_at(&mut instance, 16);
        assert_eq!(slot_id, pool::SLOT_ID_BASE);
        assert_eq!(slot_name, pool::UNBOUND_NAME);
        let (last_id, last_name) = info_at(&mut instance, (PARAM_COUNT - 1) as u32);
        assert_eq!(last_id, pool::SLOT_ID_BASE + (pool::SLOT_COUNT as u32) - 1);
        assert_eq!(last_name, pool::UNBOUND_NAME);
    }

    #[test]
    fn live_rename_keeps_the_id_value_and_gesture() {
        let (mut instance, flags) = open_plugin();
        let mut stopped = instance
            .activate(
                |_, _| ProbeAudio,
                PluginAudioConfiguration {
                    sample_rate: 48_000.0,
                    min_frames_count: 1,
                    max_frames_count: 64,
                },
            )
            .unwrap();
        let mut started = stopped.start_processing().unwrap();
        let slot = ClapId::new(pool::SLOT_ID_BASE);
        let mut events = EventBuffer::with_capacity(4);
        events.push(&ParamGestureBeginEvent::new(0, slot));
        events.push(&ParamValueEvent::new(0, slot, Pckn::match_all(), 0.4));
        render(&mut started, &events);
        let stopped = started.stop_processing();
        instance.deactivate(stopped);

        let handle = instance.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let value_before = params.get_value(&handle, slot).unwrap();
        drop(handle);
        assert!((value_before - 0.4).abs() < 1e-6);

        TEST_COMMAND.store(CMD_BIND_OSC, Ordering::Release);
        instance.call_on_main_thread_callback();

        let (id, name) = info_at(&mut instance, 16);
        assert_eq!(id, pool::SLOT_ID_BASE);
        assert_eq!(name, CATALOG[1]);
        let handle = instance.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let value_after = params.get_value(&handle, slot).unwrap();
        drop(handle);
        assert!((value_after - value_before).abs() < 1e-6);
        let bits = flags.load(Ordering::SeqCst);
        assert_eq!(bits & ParamRescanFlags::INFO.bits(), ParamRescanFlags::INFO.bits());
        assert_eq!(bits & ParamRescanFlags::TEXT.bits(), ParamRescanFlags::TEXT.bits());

        TEST_COMMAND.store(CMD_REBIND_FILTER, Ordering::Release);
        instance.call_on_main_thread_callback();
        let (id, name) = info_at(&mut instance, 16);
        assert_eq!(id, pool::SLOT_ID_BASE);
        assert_eq!(name, CATALOG[2]);
    }

    #[test]
    fn binding_does_not_clear_a_value_or_an_open_gesture() {
        let pool = Pool::new();
        pool.set_value(MACRO_COUNT, 0.4);
        pool.set_gesture(MACRO_COUNT, true);
        pool.bind(0, CATALOG[1]);
        assert!((pool.value(MACRO_COUNT) - 0.4).abs() < 1e-6);
        assert!(pool.gesture(MACRO_COUNT));
        pool.bind(0, CATALOG[2]);
        assert!((pool.value(MACRO_COUNT) - 0.4).abs() < 1e-6);
        assert!(pool.gesture(MACRO_COUNT));
        let saved = pool.save();
        let fresh = Pool::new();
        fresh.load(&saved).unwrap();
        assert_eq!(fresh.name_of(MACRO_COUNT), CATALOG[2]);
        assert!((fresh.value(MACRO_COUNT) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn state_restores_bindings_and_values() {
        let (mut instance, _) = open_plugin();
        TEST_COMMAND.store(CMD_BIND_OSC, Ordering::Release);
        instance.call_on_main_thread_callback();
        let mut stopped = instance
            .activate(
                |_, _| ProbeAudio,
                PluginAudioConfiguration {
                    sample_rate: 48_000.0,
                    min_frames_count: 1,
                    max_frames_count: 32,
                },
            )
            .unwrap();
        let mut started = stopped.start_processing().unwrap();
        let mut events = EventBuffer::with_capacity(2);
        events.push(&ParamValueEvent::new(0, ClapId::new(1), Pckn::match_all(), 0.25));
        events.push(&ParamValueEvent::new(
            0,
            ClapId::new(pool::SLOT_ID_BASE),
            Pckn::match_all(),
            0.4,
        ));
        render(&mut started, &events);
        let stopped = started.stop_processing();
        instance.deactivate(stopped);
        let mut handle = instance.plugin_handle();
        let state = handle.get_extension::<HostPluginState>().unwrap();
        let mut blob = Vec::new();
        state.save(&mut handle, &mut blob).unwrap();
        drop(handle);

        let (mut fresh, _) = open_plugin();
        let mut handle = fresh.plugin_handle();
        let state = handle.get_extension::<HostPluginState>().unwrap();
        state.load(&mut handle, &mut blob.as_slice()).unwrap();
        drop(handle);
        let (_, macro_name) = info_at(&mut fresh, 0);
        assert_eq!(macro_name, "Macro 1");
        let (id, name) = info_at(&mut fresh, 16);
        assert_eq!(id, pool::SLOT_ID_BASE);
        assert_eq!(name, CATALOG[1]);
        let (_, last) = info_at(&mut fresh, (PARAM_COUNT - 1) as u32);
        assert_eq!(last, pool::UNBOUND_NAME);
        let handle = fresh.plugin_handle();
        let params = handle.get_extension::<PluginParams>().unwrap();
        let macro_value = params.get_value(&handle, ClapId::new(1)).unwrap();
        let slot_value = params
            .get_value(&handle, ClapId::new(pool::SLOT_ID_BASE))
            .unwrap();
        assert!((macro_value - 0.25).abs() < 1e-6);
        assert!((slot_value - 0.4).abs() < 1e-6);
    }

    #[test]
    fn empty_state_is_rejected() {
        let (mut instance, _) = open_plugin();
        let mut handle = instance.plugin_handle();
        let state = handle.get_extension::<HostPluginState>().unwrap();
        let mut empty: &[u8] = &[];
        assert!(state.load(&mut handle, &mut empty).is_err());
    }

    fn render(processor: &mut StartedPluginAudioProcessor<ProbeHost>, events: &EventBuffer) {
        let mut left = vec![1.0f32; 8];
        let mut right = vec![1.0f32; 8];
        let mut ports = AudioPorts::with_capacity(2, 1);
        let mut outputs = ports.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only([
                left.as_mut_slice(),
                right.as_mut_slice(),
            ]),
        }]);
        let inputs = InputAudioBuffers::empty();
        let input_events = InputEvents::from_buffer(events);
        let mut out = EventBuffer::with_capacity(2);
        let mut output_events = OutputEvents::from_buffer(&mut out);
        processor
            .process(
                &inputs,
                &mut outputs,
                &input_events,
                &mut output_events,
                Some(0),
                None,
            )
            .unwrap();
    }
}
