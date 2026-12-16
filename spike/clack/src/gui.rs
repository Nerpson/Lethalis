// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien

//! Empty editor child for the CLAP GUI extension.
//!
//! Linux opens an X11 window. Other hosts have no editor in this spike:
//! the `x11` crate's build script needs pkg-config, which Windows does not
//! ship and which cannot cross-compile the macOS x86_64 slice.

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 180;

#[cfg(target_os = "linux")]
mod x11_child {
    use clack_plugin::prelude::PluginError;
    use std::cell::RefCell;
    use std::os::raw::{c_uint, c_ulong};

    use super::{HEIGHT, WIDTH};

    #[derive(Default)]
    pub struct Gui {
        inner: RefCell<Option<Child>>,
    }

    struct Child {
        display: usize,
        window: c_ulong,
    }

    impl Gui {
        pub fn open(&self, parent: c_ulong) -> Result<(), PluginError> {
            self.close();
            // Safety: these are the Xlib calls a CLAP GUI makes against the host
            // parent. `close` is the matching `XDestroyWindow` / `XCloseDisplay`,
            // and this cell is only touched on the main thread.
            unsafe {
                let display = x11::xlib::XOpenDisplay(std::ptr::null());
                if display.is_null() {
                    return Err(PluginError::Message("XOpenDisplay failed"));
                }
                let screen = x11::xlib::XDefaultScreen(display);
                let black = x11::xlib::XBlackPixel(display, screen);
                let child = x11::xlib::XCreateSimpleWindow(
                    display,
                    parent,
                    0,
                    0,
                    WIDTH as c_uint,
                    HEIGHT as c_uint,
                    0,
                    black,
                    0x001e_1e1e,
                );
                x11::xlib::XMapWindow(display, child);
                x11::xlib::XFlush(display);
                *self.inner.borrow_mut() = Some(Child {
                    display: display as usize,
                    window: child,
                });
            }
            Ok(())
        }

        pub fn map(&self, on: bool) {
            let guard = self.inner.borrow();
            let Some(child) = guard.as_ref() else {
                return;
            };
            unsafe {
                let display = child.display as *mut x11::xlib::Display;
                if on {
                    x11::xlib::XMapWindow(display, child.window);
                } else {
                    x11::xlib::XUnmapWindow(display, child.window);
                }
                x11::xlib::XFlush(display);
            }
        }

        pub fn close(&self) {
            let child = self.inner.borrow_mut().take();
            let Some(child) = child else {
                return;
            };
            unsafe {
                let display = child.display as *mut x11::xlib::Display;
                x11::xlib::XDestroyWindow(display, child.window);
                x11::xlib::XCloseDisplay(display);
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use x11_child::Gui;

#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub struct Gui;

#[cfg(not(target_os = "linux"))]
impl Gui {
    pub fn map(&self, _on: bool) {}

    pub fn close(&self) {}
}
