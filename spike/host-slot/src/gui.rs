// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Four buttons. Clicks only set an atomic; the main thread performs the rescan.

use clack_plugin::host::HostSharedHandle;
use clack_plugin::prelude::PluginError;
use std::os::raw::{c_int, c_uint, c_ulong};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub const WIDTH: u32 = 520;
pub const HEIGHT: u32 = 280;

pub const CMD_BIND_OSC: u32 = 1;
pub const CMD_REBIND_FILTER: u32 = 2;
pub const CMD_UNBIND: u32 = 3;
pub const CMD_BIND_ALL: u32 = 4;

#[derive(Default)]
pub struct Gui {
    stop: Arc<AtomicBool>,
    thread: std::sync::Mutex<Option<JoinHandle<()>>>,
}

struct Button {
    y: i32,
    command: u32,
    label: &'static str,
}

const BUTTONS: &[Button] = &[
    Button { y: 36, command: CMD_BIND_OSC, label: "1  Bind slot 1  ->  Osc 3 · Wavetable Pos" },
    Button { y: 84, command: CMD_REBIND_FILTER, label: "2  Rebind slot 1  ->  Filter 1 · Cutoff" },
    Button { y: 132, command: CMD_UNBIND, label: "3  Unbind slot 1  (name becomes —)" },
    Button { y: 180, command: CMD_BIND_ALL, label: "4  Rename all 512 slots" },
];

impl Gui {
    pub fn open(
        &self,
        parent: c_ulong,
        pending: Arc<AtomicU32>,
        host: HostSharedHandle<'static>,
    ) -> Result<(), PluginError> {
        self.close();
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::Release);
        let thread = std::thread::Builder::new()
            .name("lethalis-slot-gui".into())
            .spawn(move || run_window(parent, pending, host, stop))
            .map_err(|_| PluginError::Message("gui thread"))?;
        *self.thread.lock().expect("gui") = Some(thread);
        Ok(())
    }

    pub fn close(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.lock().expect("gui").take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Gui {
    fn drop(&mut self) {
        self.close();
    }
}

fn run_window(
    parent: c_ulong,
    pending: Arc<AtomicU32>,
    host: HostSharedHandle<'static>,
    stop: Arc<AtomicBool>,
) {
    // Safety: this thread owns the Display. `close` sets `stop` and joins
    // before the plugin instance, and therefore the host pointer, goes away.
    unsafe {
        let display = x11::xlib::XOpenDisplay(std::ptr::null());
        if display.is_null() {
            return;
        }
        let screen = x11::xlib::XDefaultScreen(display);
        let black = x11::xlib::XBlackPixel(display, screen);
        let white = x11::xlib::XWhitePixel(display, screen);
        let window = x11::xlib::XCreateSimpleWindow(
            display,
            parent,
            0,
            0,
            WIDTH as c_uint,
            HEIGHT as c_uint,
            0,
            black,
            0x001e_1e22,
        );
        x11::xlib::XSelectInput(
            display,
            window,
            x11::xlib::ExposureMask | x11::xlib::ButtonPressMask,
        );
        x11::xlib::XMapWindow(display, window);
        x11::xlib::XFlush(display);
        let mut event = std::mem::zeroed();
        while !stop.load(Ordering::Acquire) {
            while x11::xlib::XPending(display) > 0 {
                x11::xlib::XNextEvent(display, &mut event);
                match event.get_type() {
                    x11::xlib::Expose => draw(display, window, screen, white),
                    x11::xlib::ButtonPress => {
                        let press = event.button;
                        if let Some(command) = button_at(press.y) {
                            pending.store(command, Ordering::Release);
                            host.request_callback();
                        }
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        x11::xlib::XDestroyWindow(display, window);
        x11::xlib::XCloseDisplay(display);
    }
}

fn button_at(y: c_int) -> Option<u32> {
    for button in BUTTONS {
        if y >= button.y && y < button.y + 36 {
            return Some(button.command);
        }
    }
    None
}

unsafe fn draw(
    display: *mut x11::xlib::Display,
    window: c_ulong,
    screen: i32,
    pixel: u64,
) {
    let gc = x11::xlib::XCreateGC(display, window, 0, std::ptr::null_mut());
    x11::xlib::XSetForeground(display, gc, pixel);
    let title = c"Lethalis host slots: 16 macros + 512 slots";
    x11::xlib::XDrawString(display, window, gc, 16, 22, title.as_ptr(), 44);
    for button in BUTTONS {
        x11::xlib::XDrawRectangle(display, window, gc, 12, button.y, 496, 36);
        let cstr = std::ffi::CString::new(button.label).unwrap_or_else(|_| c"?".into());
        x11::xlib::XDrawString(
            display,
            window,
            gc,
            24,
            button.y + 24,
            cstr.as_ptr(),
            cstr.as_bytes().len() as i32,
        );
    }
    let _ = screen;
    x11::xlib::XFreeGC(display, gc);
}
