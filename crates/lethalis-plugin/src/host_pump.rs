// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! How the embedded editor shares the host's UI thread.
//!
//! FL Studio paints its playlist on that thread. A frame-rate present, or a
//! paint message that is never cleared, keeps the thread inside the plugin
//! and the playlist stops repainting. Dragging a window then leaves a trail.
//!
//! None of this runs on the audio thread.

use std::time::Duration;

/// Win32 `WS_CLIPCHILDREN` (`0x02000000`).
///
/// The parent needs this bit so it does not paint the editor's pixels and
/// then leave them in place when a window moves.
pub const CLIP_CHILDREN: u32 = 0x0200_0000;

/// Win32 `WS_CLIPSIBLINGS` (`0x04000000`).
///
/// The editor needs this bit so a paint does not draw into a sibling.
pub const CLIP_SIBLINGS: u32 = 0x0400_0000;

/// How long an idle editor waits before the next poll.
///
/// `iced_baseview` can present from this timer when a redraw is still
/// requested. `AutoNoVsync` on a child window falls through to a blocking
/// `Fifo` acquire on the host UI thread. One wake a second leaves that
/// thread time to paint. Damage from the host still draws immediately: that
/// paint is not this timer.
pub const IDLE_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Class-name prefix of the window `baseview` 0.4.1 registers.
///
/// The released crate names it `Baseview-{uuid}`. The prefix is how the
/// shim finds that child without a patched `baseview`.
const EDITOR_CLASS_PREFIX: &[u16] = &[
    b'B' as u16,
    b'a' as u16,
    b's' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'e' as u16,
    b'w' as u16,
    b'-' as u16,
];

/// What to do with one `WM_PAINT` on the embedded child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintDispatch {
    /// The update region is empty. The default window procedure has to
    /// clear that internal paint. Forwarding it leaves the paint pending,
    /// and the host never paints its other windows.
    ClearWithoutDrawing,
    /// The host damaged the window. The editor draws.
    Draw,
}

/// Whether this wake may present on the host UI thread.
///
/// A rejected pacer wake does not present. Host damage does, even when the
/// pacer would have waited, because those pixels are already invalid.
///
/// # Examples
///
/// ```
/// use lethalis_plugin::gui::present_on_host_thread;
///
/// assert!(!present_on_host_thread(false, false));
/// assert!(present_on_host_thread(true, false));
/// assert!(present_on_host_thread(false, true));
/// ```
#[must_use]
pub const fn present_on_host_thread(pacer_accepted: bool, host_damaged: bool) -> bool {
    pacer_accepted || host_damaged
}

/// Child style after the host shim.
///
/// Existing bits stay. `WS_CLIPSIBLINGS` and `WS_CLIPCHILDREN` are added.
/// `baseview` 0.4.1 creates a parented window as `WS_CHILD` only.
///
/// # Examples
///
/// ```
/// use lethalis_plugin::gui::{CLIP_CHILDREN, CLIP_SIBLINGS, child_style_for_host};
///
/// let child = child_style_for_host(0x4000_0000);
/// assert_eq!(child & CLIP_SIBLINGS, CLIP_SIBLINGS);
/// assert_eq!(child & CLIP_CHILDREN, CLIP_CHILDREN);
/// assert_eq!(child_style_for_host(child), child);
/// ```
#[must_use]
pub const fn child_style_for_host(style: u32) -> u32 {
    style | CLIP_SIBLINGS | CLIP_CHILDREN
}

/// Parent style after the host shim.
///
/// Only `WS_CLIPCHILDREN` is added. `WS_CLIPSIBLINGS` on the parent would
/// clip the parent's own siblings, which belongs to the host.
///
/// # Examples
///
/// ```
/// use lethalis_plugin::gui::{CLIP_CHILDREN, CLIP_SIBLINGS, parent_style_for_host};
///
/// let parent = parent_style_for_host(0x00CF_0000);
/// assert_eq!(parent & CLIP_CHILDREN, CLIP_CHILDREN);
/// assert_eq!(parent & CLIP_SIBLINGS, 0);
/// ```
#[must_use]
pub const fn parent_style_for_host(style: u32) -> u32 {
    style | CLIP_CHILDREN
}

/// How to dispatch one paint. An empty update region is not damage.
///
/// # Examples
///
/// ```
/// use lethalis_plugin::gui::{PaintDispatch, paint_dispatch};
///
/// assert_eq!(paint_dispatch(false), PaintDispatch::ClearWithoutDrawing);
/// assert_eq!(paint_dispatch(true), PaintDispatch::Draw);
/// ```
#[must_use]
pub const fn paint_dispatch(has_update_rect: bool) -> PaintDispatch {
    if present_on_host_thread(false, has_update_rect) {
        PaintDispatch::Draw
    } else {
        PaintDispatch::ClearWithoutDrawing
    }
}

/// Whether `name` is the editor window `baseview` 0.4.1 created.
///
/// `name` is the window class in UTF-16, without the trailing null.
///
/// # Examples
///
/// ```
/// use lethalis_plugin::gui::class_name_is_editor;
///
/// let class: Vec<u16> = "Baseview-6f0c".encode_utf16().collect();
/// assert!(class_name_is_editor(&class));
/// assert!(!class_name_is_editor(&"Other".encode_utf16().collect::<Vec<_>>()));
/// ```
#[must_use]
pub fn class_name_is_editor(name: &[u16]) -> bool {
    name.starts_with(EDITOR_CLASS_PREFIX)
}
