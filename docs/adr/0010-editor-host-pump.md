---
status: accepted
date: 2026-12-16
decision-makers: Nicolas Jullien
---

# Keep the embedded editor off the host's frame clock

## Context and Problem Statement

FL Studio 2026 loads the Windows x64 CLAP and plays it. With the editor open, the playlist stops repainting: dragging the editor or the Channel rack leaves a trail of both windows. Issue [#34](https://gitlab.com/Nerpson/lethalis/-/work_items/34).

[ADR-0005](0005-gui.md) hosts the editor with iced_baseview 0.6 on baseview 0.4.1 and wgpu, present mode `AutoNoVsync`, and a 60 Hz poll as the frame clock. iced_baseview forces vsync off, so this crate cannot select `Mailbox` or `Fifo` through its settings. On a child HWND, `AutoNoVsync` can fall through to a blocking `Fifo` acquire on the host UI thread. baseview 0.4.1 also creates that child as `WS_CHILD` with no clip styles, and its `WM_PAINT` handler returns without clearing an empty update region (baseview issue 381, open in 0.4.1 and 0.4.2). Windows then keeps delivering that paint, and the host does not paint its other windows. Input still arrives, so a drag moves the windows and leaves the old pixels behind.

The live window is a text column. The knob, the meter, and the cable are drawn by the headless path. That is not a failed rasterizer.

Dependencies stay at the released versions. baseview, iced_baseview, and wgpu are not patched.

## Decision Drivers

- The host UI thread has to keep painting while the editor is open.
- The present mode stays `AutoNoVsync`. iced_baseview 0.6 does not offer another one without an environment variable this crate does not read.
- No fork and no patch of baseview, iced_baseview, or wgpu.
- The audio thread does not take part.

## Considered Options

- Idle poll of one second, clip styles on the child and `WS_CLIPCHILDREN` on the parent, and `DefWindowProc` for an empty paint. Real damage is still drawn by baseview.
- Switch the present mode to `Mailbox` or `Fifo`.
- Replace the embedded renderer with tiny-skia.
- Patch baseview so the child is created with clip styles and an empty paint is cleared.

## Decision Outcome

Chosen option: "idle poll, clip styles, and `DefWindowProc` for an empty paint", because it uses the released crates and gives the host UI thread back. `AutoNoVsync` stays. A rejected pacer wake does not present. Host damage does. The 60 Hz gate in `lethalis-gui` still drops wakes that are faster than a frame when a poll does arrive. [ADR-0005](0005-gui.md) chose the toolkit and the present mode; this decision replaces only the 60 Hz poll as the embedded editor's frame clock.

### Consequences

- Good, because an idle editor no longer presents at frame rate on the host UI thread.
- Good, because an empty `WM_PAINT` is cleared, which is the loop that starves every other window's paint while input still works.
- Good, because the child no longer paints into its siblings, and the parent no longer paints under the editor.
- Bad, because a failed first present is retried on the one-second poll, not on the next frame. Showing the window still paints immediately.
- Bad, because a later meter that needs a faster poll has to present only when the pacer accepts the wake or the host damaged the window. Shortening the poll back to 60 Hz reopens this bug.
- Bad, because the shim finds the child by the `Baseview-` class prefix of baseview 0.4.1. A later baseview that renames that class needs a new shim, not a silent failure.

### Confirmation

`an_idle_editor_does_not_present_on_the_host_thread` fails on the previous poll of 1/60 s. It passes when the poll is one second, a rejected pacer wake does not present, host damage does, the clip bits are the Win32 values, and an empty update rectangle is not drawn. The Windows build typechecks the shim. FL Studio on a machine is still the check that the trails are gone. The editor text is unchanged.

## Pros and Cons of the Options

### Idle poll, clip styles, and DefWindowProc for an empty paint

- Good, because the host thread is free while the editor is idle, and an empty paint cannot spin.
- Good, because baseview, iced_baseview, and wgpu stay on the released versions.
- Bad, because the shim is Win32-specific and depends on baseview's class name.

### Mailbox or Fifo

- Bad, because iced_baseview overwrites `vsync` and the only selector left is `ICED_PRESENT_MODE`, which this crate does not read.
- Bad, because `Mailbox` does not clear an empty `WM_PAINT`, and `Fifo` is the blocking acquire this bug is avoiding.

### tiny-skia for the embedded window

- Good, because it would not create a DXGI swap chain on the child.
- Bad, because the window already draws its text. The trail is the host thread, not a missing rasterizer. The cable shader stays on wgpu.

### Patch baseview

- Good, because the clip styles and the empty paint belong in the windowing crate.
- Bad, because the project does not patch dependencies. baseview 0.4.2 has the same paint bug, and no release fixes it.
