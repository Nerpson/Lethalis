// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Win32 adjustments around the released `baseview` 0.4.1 child window.
//!
//! The crate creates that child as `WS_CHILD` with no clip styles, and its
//! paint handler returns without clearing an empty update region. Windows
//! then delivers that paint ahead of every other window, so FL Studio stops
//! repainting its playlist. This module sets the clip bits and, for an empty
//! paint only, calls the default window procedure. Real damage is forwarded
//! to `baseview`. `baseview` itself is not patched.
//!
//! # Real-time safety
//!
//! This runs on the host UI thread, inside `set_parent` and the window
//! procedure. It does not run on the audio thread. The paint path does not
//! allocate.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows_sys::Win32::Foundation::{
    FALSE, GetLastError, HWND, LPARAM, LRESULT, RECT, SetLastError, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::GetUpdateRect;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, EnumChildWindows, GWL_STYLE, GWLP_WNDPROC, GetClassNameW, GetWindowLongW,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowLongW, SetWindowPos, WM_NCDESTROY, WM_PAINT,
};

use crate::host_pump::{
    PaintDispatch, child_style_for_host, class_name_is_editor, paint_dispatch,
    parent_style_for_host,
};

type WindowProc =
    unsafe extern "system" fn(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;

thread_local! {
    static PREVIOUS_PROC: RefCell<HashMap<isize, WindowProc>> = RefCell::new(HashMap::new());
}

/// Give the editor child and its parent the clip styles, and install the
/// empty-paint handler on the child.
///
/// # Safety
///
/// `parent` must be a live Win32 `HWND` for this call. The editor window
/// `baseview` just created must be a descendant of it. Called on the host UI
/// thread, from `set_parent`, before the host shows the window.
///
/// # Errors
///
/// Returns a static message when the child cannot be found, a style cannot
/// be read or written, or the previous window procedure cannot be saved.
pub(crate) unsafe fn install(parent: *mut c_void) -> Result<(), &'static str> {
    // `HWND` is `*mut c_void` in windows-sys 0.61.
    let parent = parent as HWND;
    let child = find_editor_child(parent)?;
    rewrite_style(child, child_style_for_host)?;
    rewrite_style(parent, parent_style_for_host)?;
    frame_changed(child)?;
    frame_changed(parent)?;
    subclass(child)?;
    Ok(())
}

fn find_editor_child(parent: HWND) -> Result<HWND, &'static str> {
    let mut found = Vec::new();
    // SAFETY: `found` stays alive until `EnumChildWindows` returns. The
    // callback only appends HWND values. `parent` is the host window from
    // `install`.
    unsafe {
        EnumChildWindows(
            parent,
            Some(collect_baseview),
            (&raw mut found).cast::<c_void>() as isize,
        );
    }
    match found.as_slice() {
        [child] => Ok(*child),
        [] => Err("the editor child window was not created"),
        _ => Err("the editor parent has more than one baseview window"),
    }
}

unsafe extern "system" fn collect_baseview(hwnd: HWND, lparam: LPARAM) -> i32 {
    if class_is_editor(hwnd) {
        // SAFETY: `lparam` is the `Vec<HWND>` in `find_editor_child`, and
        // that function waits until this enumeration returns.
        let found = unsafe { &mut *(lparam as *mut Vec<HWND>) };
        found.push(hwnd);
    }
    1
}

fn class_is_editor(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    let capacity = i32::try_from(name.len()).unwrap_or(i32::MAX);
    // SAFETY: `name` is a writable buffer of `capacity` characters, and
    // `hwnd` is a window the enumeration just passed in.
    let length = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), capacity) };
    if length <= 0 {
        return false;
    }
    let length = usize::try_from(length).unwrap_or(0);
    class_name_is_editor(&name[..length.min(name.len())])
}

fn rewrite_style(hwnd: HWND, rewrite: fn(u32) -> u32) -> Result<(), &'static str> {
    // SAFETY: `SetLastError` has no pointer arguments.
    unsafe { SetLastError(0) };
    // SAFETY: `hwnd` is the editor child or the host parent from `install`,
    // both live on this thread. `GWL_STYLE` reads a 32-bit style, not a pointer.
    let previous = unsafe { GetWindowLongW(hwnd, GWL_STYLE) };
    if previous == 0 {
        // SAFETY: reads the thread's last-error code.
        let error = unsafe { GetLastError() };
        if error != 0 {
            return Err("the editor window style could not be read");
        }
    }
    let bits = previous.cast_unsigned();
    let updated = rewrite(bits);
    if updated == bits {
        return Ok(());
    }
    // SAFETY: `SetLastError` has no pointer arguments.
    unsafe { SetLastError(0) };
    // SAFETY: same window as the read. The style bits are the previous
    // value with the clip bits from `host_pump` added. `cast_signed`
    // keeps those bits.
    let written = unsafe { SetWindowLongW(hwnd, GWL_STYLE, updated.cast_signed()) };
    if written == 0 {
        // SAFETY: reads the thread's last-error code.
        let error = unsafe { GetLastError() };
        if error != 0 {
            return Err("the editor window style could not be set");
        }
    }
    Ok(())
}

fn frame_changed(hwnd: HWND) -> Result<(), &'static str> {
    // SAFETY: `hwnd` is live. The flags do not move, size, or activate it.
    // `SWP_FRAMECHANGED` makes Windows honour the style bits just written.
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
    };
    if ok == FALSE {
        Err("the editor window style did not take effect")
    } else {
        Ok(())
    }
}

fn subclass(hwnd: HWND) -> Result<(), &'static str> {
    // SAFETY: replaces the procedure for this editor child only. The
    // previous procedure is baseview's, and `wnd_proc` chains to it for
    // every message except an empty paint. A zero result is not a procedure
    // we can call.
    let previous = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wnd_proc as *const () as isize) };
    if previous == 0 {
        return Err("the editor window procedure could not be installed");
    }
    // SAFETY: `previous` is the window procedure `SetWindowLongPtrW` returned
    // for this live window. It is a code pointer, not a data pointer.
    let previous = unsafe { std::mem::transmute::<isize, WindowProc>(previous) };
    PREVIOUS_PROC.with(|procs| {
        procs.borrow_mut().insert(hwnd_key(hwnd), previous);
    });
    Ok(())
}

fn hwnd_key(hwnd: HWND) -> isize {
    hwnd as isize
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_PAINT
        && paint_dispatch(has_update_rect(hwnd)) == PaintDispatch::ClearWithoutDrawing
    {
        // SAFETY: an empty paint has nothing for baseview to draw. The
        // default procedure calls `BeginPaint`/`EndPaint`, which clears the
        // pending paint. Leaving it pending starves the host.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    if msg == WM_NCDESTROY {
        let previous = PREVIOUS_PROC.with(|procs| procs.borrow_mut().remove(&hwnd_key(hwnd)));
        if let Some(previous) = previous {
            // SAFETY: `previous` is the procedure installed before ours, and
            // the window is being destroyed on this thread.
            return unsafe { previous(hwnd, msg, wparam, lparam) };
        }
        // SAFETY: no saved procedure remains. The default procedure finishes
        // destruction. This window is on the host UI thread.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    if let Some(previous) = PREVIOUS_PROC.with(|procs| procs.borrow().get(&hwnd_key(hwnd)).copied())
    {
        // SAFETY: `previous` is baseview's procedure for this window. The
        // map borrow ended before this call, so a re-entrant paint can look
        // the procedure up again.
        return unsafe { previous(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: the procedure map has no entry for this window. The default
    // procedure is the only remaining handler, on the host UI thread.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn has_update_rect(hwnd: HWND) -> bool {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `rect` is a writable `RECT`, and `FALSE` does not erase the
    // background. The call does not validate the region.
    let ok = unsafe { GetUpdateRect(hwnd, &raw mut rect, FALSE) };
    ok != FALSE && rect.right > rect.left && rect.bottom > rect.top
}

#[cfg(test)]
mod tests {
    #[test]
    fn clip_constants_match_win32() {
        assert_eq!(
            crate::host_pump::CLIP_CHILDREN,
            windows_sys::Win32::UI::WindowsAndMessaging::WS_CLIPCHILDREN
        );
        assert_eq!(
            crate::host_pump::CLIP_SIBLINGS,
            windows_sys::Win32::UI::WindowsAndMessaging::WS_CLIPSIBLINGS
        );
    }
}
