// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Empty editor: a child window and nothing drawn in it.
//!
//! The window is a baseview window parented into the host view, which is the
//! hook `nice-plug-iced` also uses (`iced_baseview`). The spike does not pull
//! iced into this binary; the adapter is checked separately.

use baseview::{HandlerError, WindowContext, WindowSettings, dpi::LogicalSize};
use nice_plug::context::gui::GuiContext;
use nice_plug::editor::dpi::NativeSize;
use nice_plug::editor::{EditorHandle, HostMethods, SpawnedEditor};
use nice_plug::prelude::*;
use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

pub struct EmptyEditor {
    open: Arc<AtomicBool>,
    scale_bits: Arc<AtomicU32>,
}

impl EmptyEditor {
    pub fn new() -> Self {
        Self {
            open: Arc::new(AtomicBool::new(false)),
            scale_bits: Arc::new(AtomicU32::new(1.0f32.to_bits())),
        }
    }
}

// `window` and `open` keep the child window and its open-flag alive for the
// handler. Nothing else reads them; the host drives the window through baseview.
#[allow(dead_code)]
struct EmptyWindow {
    window: WindowContext,
    poll_timer: baseview::TimerHandle,
    open: Arc<AtomicBool>,
    scale_bits: Arc<AtomicU32>,
}

impl baseview::WindowHandler for EmptyWindow {
    fn poll(&self) {}

    fn draw(&self) -> Result<(), HandlerError> {
        Ok(())
    }

    fn on_event(&self, _event: baseview::Event) -> baseview::EventStatus {
        baseview::EventStatus::Ignored
    }

    fn resized(&self, new_size: baseview::WindowSize) -> Result<(), HandlerError> {
        self.scale_bits
            .store((new_size.scale_factor as f32).to_bits(), Ordering::Relaxed);
        Ok(())
    }

    fn on_timer(&self, timer: &baseview::TimerHandle) {
        if timer == &self.poll_timer {
            self.poll();
        }
    }
}

pub struct EmptyEditorHandle {
    open: Arc<AtomicBool>,
    scale_bits: Arc<AtomicU32>,
}

impl Drop for EmptyEditorHandle {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Release);
    }
}

impl EditorHandle for EmptyEditorHandle {
    type Window = baseview::Window;
    type Error = baseview::Error;

    fn run_until_closed(window: Self::Window) -> Result<(), Self::Error> {
        window.run_until_closed()
    }

    fn set_parent(
        &self,
        parent: ParentWindowHandle,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        window.set_parent(&parent)
    }

    fn show(&self, window: &Self::Window) -> Result<(), Self::Error> {
        window.show()
    }

    fn hide(&self, window: &Self::Window) -> Result<(), Self::Error> {
        window.hide()
    }

    fn host_main_thread_callback(&self, window: &Self::Window) {
        window.host_main_thread_callback();
    }

    fn set_size(
        &self,
        new_size: NativeSize<u32>,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        window.resize(new_size)
    }

    fn set_fallback_scale_factor(
        &self,
        scale_factor: f64,
        window: &Self::Window,
    ) -> Result<(), Self::Error> {
        self.scale_bits
            .store((scale_factor as f32).to_bits(), Ordering::Relaxed);
        window.suggest_fallback_scale_factor(scale_factor)
    }

    fn param_value_changed(&self, _id: &str, _normalized_value: f32) {}

    fn param_modulation_changed(&self, _id: &str, _modulation_offset: f32) {}
}

impl Editor for EmptyEditor {
    type Handle = EmptyEditorHandle;

    fn spawn(
        &self,
        parent: Option<ParentWindowHandle>,
        wait_for_parent: bool,
        fallback_scale_factor: Option<f64>,
        _gui_context: GuiContext,
        host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Self::Handle>, Box<dyn Error>> {
        let open = Arc::clone(&self.open);
        let scale_bits = Arc::clone(&self.scale_bits);
        let open_for_window = Arc::clone(&open);
        let scale_for_window = Arc::clone(&scale_bits);

        let host = {
            struct HostCallbackAdapter {
                host: Box<dyn nice_plug::editor::HostCallbacks>,
            }
            impl baseview::host::HostCallbacks for HostCallbackAdapter {
                fn request_resize(
                    &mut self,
                    new_size: baseview::WindowSize,
                ) -> Result<(), HandlerError> {
                    self.host
                        .request_resize(new_size.physical.into(), new_size.scale_factor)
                        .map_err(HandlerError::from_boxed)
                }

                fn destroyed(&mut self) {
                    self.host.destroyed();
                }
            }
            struct HostMainThreadCallerAdapter {
                host: Box<dyn nice_plug::editor::HostMainThreadCaller>,
            }
            impl baseview::host::HostMainThreadCaller for HostMainThreadCallerAdapter {
                fn call_main_thread(&mut self) {
                    self.host.call_main_thread();
                }
            }
            host.map(|host| {
                baseview::host::Host::new()
                    .with_callbacks(HostCallbackAdapter {
                        host: host.callbacks,
                    })
                    .with_main_thread(HostMainThreadCallerAdapter {
                        host: host.main_thread_caller,
                    })
            })
        };

        let window = baseview::Window::create_with_host(
            WindowSettings::new()
                .with_title("Lethalis")
                .with_size(LogicalSize::new(WIDTH as f32, HEIGHT as f32))
                .with_resizable(false)
                .with_parent(parent.as_ref())
                .with_wait_for_parent(wait_for_parent)
                .with_fallback_scale_factor(fallback_scale_factor),
            move |window: WindowContext| -> Result<EmptyWindow, HandlerError> {
                let poll_timer = window.create_timer(Duration::from_secs_f64(1.0 / 30.0))?;
                Ok(EmptyWindow {
                    window,
                    poll_timer,
                    open: open_for_window,
                    scale_bits: scale_for_window,
                })
            },
            host,
        )?;

        open.store(true, Ordering::Release);

        Ok(SpawnedEditor {
            handle: EmptyEditorHandle { open, scale_bits },
            window,
        })
    }

    fn size(&self) -> NativeSize<u32> {
        let scale = f32::from_bits(self.scale_bits.load(Ordering::Relaxed)) as f64;
        NativeSize::from_size(LogicalSize::new(WIDTH as f32, HEIGHT as f32).into(), scale)
    }

    unsafe fn assume_standalone_in_process(&self) {
        // Safety: the standalone binary is the only caller, and it does not
        // host other plugins. Same contract as `Editor::assume_standalone_in_process`.
        unsafe {
            baseview::assume_standalone_in_process();
        }
    }
}
