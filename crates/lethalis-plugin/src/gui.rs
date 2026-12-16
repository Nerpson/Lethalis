// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! CLAP GUI extension that parents the iced editor.
//!
//! The host asks for an embedded window. [`Session`] answers with the
//! platform's native API (X11, Win32, or Cocoa) and the size from
//! [`lethalis_gui::surface`]. `set_parent` opens that editor with
//! `iced_baseview` 0.6 inside the host window. `lethalis-gui` does not name
//! clack, baseview, or `iced_baseview`.
//!
//! The present mode is [`PRESENT_MODE`]. `iced_baseview` forces vsync off for
//! a plugin, and `iced_wgpu` 0.14 maps that flag to `AutoNoVsync`. This module
//! does not consult an environment override for the present mode. On a child
//! window that mode can fall through to a blocking `Fifo` acquire. The poll
//! interval is therefore [`POLL_INTERVAL`], once a second while the editor is
//! idle, not 60 Hz. Host damage still draws from the host's own paint.
//!
//! On Windows the child `baseview` creates is `WS_CHILD` without clip styles,
//! and an empty `WM_PAINT` is not cleared. The Windows shim adds the clip
//! bits and clears that empty paint. `baseview` is not patched.
//!
//! # Real-time safety
//!
//! None of this runs on the audio thread. Opening the window allocates.
//! [`crate::shell::SilentAudio::process`] does not touch the editor.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGuiImpl, Window};
use clack_plugin::prelude::*;
use iced_baseview::baseview::dpi::LogicalSize;
use iced_baseview::widget::{Column, Container, Text};
use iced_baseview::{
    Element, IcedWindowSettings, Length, PollSubNotifier, Settings, Subscription, Task,
    application, create_window, poll_events,
};
use lethalis_gui::{Editor, FramePacer, HEIGHT, WIDTH};

use crate::host_pump;
use crate::identity;
use crate::shell::MainThread;

pub use crate::host_pump::{
    CLIP_CHILDREN, CLIP_SIBLINGS, IDLE_POLL_INTERVAL, PaintDispatch, child_style_for_host,
    class_name_is_editor, paint_dispatch, parent_style_for_host, present_on_host_thread,
};

/// wgpu present mode requested for the editor.
///
/// `Settings::vsync` is false, which `iced_wgpu` 0.14 turns into this mode.
pub const PRESENT_MODE: iced_baseview::wgpu::PresentMode =
    iced_baseview::wgpu::PresentMode::AutoNoVsync;

/// How often the parented editor polls while it is idle.
///
/// This is not the 60 Hz gate. A poll at frame rate makes `iced_baseview`
/// present on the host UI thread. FL Studio then stops painting its
/// workspace. [`lethalis_gui::FramePacer`] still drops wakes that are faster
/// than 60 Hz when a poll does arrive. Host damage draws without waiting
/// for this interval.
pub const POLL_INTERVAL: Duration = host_pump::IDLE_POLL_INTERVAL;

/// iced settings for the editor window.
///
/// Vsync is off. The shell in `iced_baseview` also forces that flag off, so a
/// present cannot block the host. This does not consult the environment.
#[must_use]
pub fn editor_settings() -> Settings {
    Settings {
        vsync: false,
        ..Settings::default()
    }
}

/// Editor window negotiated with the host. Main thread only.
pub(crate) struct Session {
    created: Cell<bool>,
    scale: Cell<f32>,
    window: RefCell<Option<iced_baseview::baseview::Window>>,
}

impl Session {
    pub(crate) fn new() -> Self {
        Self {
            created: Cell::new(false),
            scale: Cell::new(1.0),
            window: RefCell::new(None),
        }
    }

    fn supports(&self, configuration: GuiConfiguration<'_>) -> bool {
        let _ = self;
        !configuration.is_floating && configuration.api_type == embedded_api()
    }

    fn create(&self, configuration: GuiConfiguration<'_>) -> Result<(), PluginError> {
        if !self.supports(configuration) {
            return Err(PluginError::Message(
                "the editor is an embedded native window",
            ));
        }
        if self.created.get() {
            return Err(PluginError::Message("the editor is already created"));
        }
        self.created.set(true);
        Ok(())
    }

    fn destroy(&self) {
        self.created.set(false);
        drop(self.window.borrow_mut().take());
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        if !self.created.get() {
            return Err(PluginError::Message("the editor has not been created"));
        }
        #[allow(clippy::cast_possible_truncation)]
        let scale = scale as f32;
        if lethalis_gui::surface(WIDTH, HEIGHT, scale).is_none() {
            return Err(PluginError::Message("the editor scale is not usable"));
        }
        self.scale.set(scale);
        Ok(())
    }

    fn size(&self) -> Option<GuiSize> {
        let frame = lethalis_gui::surface(WIDTH, HEIGHT, self.scale.get())?;
        Some(GuiSize {
            width: frame.width,
            height: frame.height,
        })
    }

    fn set_parent(&self, parent: &Window<'_, '_>) -> Result<(), PluginError> {
        if !self.created.get() {
            return Err(PluginError::Message("the editor has not been created"));
        }
        let scale = self.scale.get();
        let settings = IcedWindowSettings::new()
            .with_title(identity::PRODUCT_NAME)
            .with_size(LogicalSize::new(f64::from(WIDTH), f64::from(HEIGHT)))
            .with_resizable(false)
            .with_scale_factor(scale)
            .with_parent(Some(parent))
            .with_poll_interval(POLL_INTERVAL)
            .with_ignore_non_modifier_keys(true);
        let (window, _messages) = create_window(
            settings,
            PollSubNotifier::new(),
            move |_size| {
                Ok(
                    application(EditorState::boot, EditorState::update, EditorState::view)
                        .settings(editor_settings())
                        .subscription(EditorState::subscription)
                        .scale_factor(move |_state| scale)
                        .run(),
                )
            },
            None,
        )
        .map_err(|_| PluginError::Message("the editor window did not open"))?;
        #[cfg(target_os = "windows")]
        {
            let Some(hwnd) = parent.as_win32_hwnd() else {
                drop(window);
                return Err(PluginError::Message(
                    "the editor parent is not a Win32 window",
                ));
            };
            // SAFETY: `hwnd` is the host parent CLAP passed into `set_parent`,
            // and `create_window` just parented the editor to it on this
            // thread. The host keeps the parent alive until `destroy`.
            if let Err(error) = unsafe { crate::win_embed::install(hwnd) } {
                drop(window);
                return Err(PluginError::Message(error));
            }
        }
        *self.window.borrow_mut() = Some(window);
        Ok(())
    }

    fn show(&self) -> Result<(), PluginError> {
        let window = self.window.borrow();
        let Some(window) = window.as_ref() else {
            return Err(PluginError::Message("the editor has no parent"));
        };
        window
            .show()
            .map_err(|_| PluginError::Message("the editor did not show"))
    }

    fn hide(&self) -> Result<(), PluginError> {
        let window = self.window.borrow();
        let Some(window) = window.as_ref() else {
            return Err(PluginError::Message("the editor has no parent"));
        };
        window
            .hide()
            .map_err(|_| PluginError::Message("the editor did not hide"))
    }
}

impl PluginGuiImpl for MainThread<'_> {
    fn is_api_supported(&self, configuration: GuiConfiguration) -> bool {
        self.gui.supports(configuration)
    }

    fn get_preferred_api(&self) -> Option<GuiConfiguration<'_>> {
        Some(GuiConfiguration {
            api_type: embedded_api(),
            is_floating: false,
        })
    }

    fn create(&self, configuration: GuiConfiguration) -> Result<(), PluginError> {
        self.gui.create(configuration)
    }

    fn destroy(&self) {
        self.gui.destroy();
    }

    fn set_scale(&self, scale: f64) -> Result<(), PluginError> {
        self.gui.set_scale(scale)
    }

    fn get_size(&self) -> Option<GuiSize> {
        self.gui.size()
    }

    fn can_resize(&self) -> bool {
        false
    }

    fn set_size(&self, size: GuiSize) -> Result<(), PluginError> {
        if self.gui.size() == Some(size) {
            Ok(())
        } else {
            Err(PluginError::Message("the editor does not resize"))
        }
    }

    fn set_parent(&self, window: Window) -> Result<(), PluginError> {
        self.gui.set_parent(&window)
    }

    fn set_transient(&self, _window: Window) -> Result<(), PluginError> {
        Err(PluginError::Message(
            "the editor is embedded in the host window",
        ))
    }

    fn show(&self) -> Result<(), PluginError> {
        self.gui.show()
    }

    fn hide(&self) -> Result<(), PluginError> {
        self.gui.hide()
    }
}

fn embedded_api() -> GuiApiType<'static> {
    #[cfg(target_os = "windows")]
    {
        GuiApiType::WIN32
    }
    #[cfg(target_os = "macos")]
    {
        GuiApiType::COCOA
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        GuiApiType::X11
    }
}

struct EditorState {
    editor: Editor,
    pacer: FramePacer,
}

#[derive(Clone, Copy)]
enum UiMessage {
    Poll,
}

impl EditorState {
    fn boot() -> (Self, Task<UiMessage>) {
        (
            Self {
                editor: Editor::new(),
                pacer: FramePacer::new(),
            },
            Task::none(),
        )
    }

    fn update(&mut self, message: UiMessage) -> Task<UiMessage> {
        match message {
            UiMessage::Poll => {
                // A poll is not host damage. The pacer records whether a
                // later animation frame would be allowed. This wake does
                // not schedule a present: the idle poll interval is the
                // only timer, and a rejected wake must not shorten it.
                let _allowed =
                    present_on_host_thread(self.pacer.should_draw(Instant::now()), false);
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, UiMessage> {
        let gain = format!("{:.3}", self.editor.gain().get());
        let voices = format!("{}", self.editor.meter_count());
        Container::new(
            Column::new()
                .push(Text::new("Lethalis"))
                .push(Text::new(gain))
                .push(Text::new(voices))
                .spacing(8),
        )
        .width(Length::Fixed(WIDTH))
        .height(Length::Fixed(HEIGHT))
        .padding(16)
        .into()
    }

    fn subscription(_state: &Self) -> Subscription<UiMessage> {
        poll_events().map(|()| UiMessage::Poll)
    }
}
