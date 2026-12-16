<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# CLAP shell

`lethalis-plugin` exports one CLAP. The library is both a cdylib and an
rlib. The cdylib is what a host loads. Its entry symbol is `clap_entry`.
The rlib is what the in-process tests link.

The framework is clack 0.2.0, taken from crates.io as released:
`clack-plugin` and `clack-extensions` are normal dependencies, pinned to
`=0.2.0`. `clack-host` is a dev-dependency, same version, and only the load
test uses it. `lethalis-engine` and `lethalis-gui` do not name clack. The
workspace has no `[patch]` and no git dependency. Nothing in this change
patches, forks, or proposes a change to clack.

The shape follows
[ADR-0002](https://gitlab.com/Nerpson/lethalis/-/merge_requests/2), which is
still proposed. A green test here does not accept that ADR. `cargo xtask wrap`
fetches clap-wrapper tag `v0.18.0` (commit `c3a2531`) and does not edit
that tree. The released lists set CMake policy `CMP0149`, so the build
needs CMake 3.27 or newer. The Linux job installs the Kitware 3.28.6
binary, because its image ships 3.25. It builds a Linux `Lethalis.vst3` and a standalone named
`Lethalis`. The factory announces one class, `kVstAudioEffectClass`, with
the processor id from `identity.rs`. The edit controller id stays reserved
and is not passed to the build. Note-expression forwarding stays off.
Windows is configured as a folder bundle (`WINDOWS_FOLDER_VST3`, and
`CLAP_WRAPPER_WINDOWS_SINGLE_FILE` off) whose folders for this milestone
are `x86_64-win` and `arm64-win`. This job does not cross-compile those
folders, and it does not build AUv2. The standalone's macOS bundle id is
`com.nerpson.lethalis.app`. Windows and macOS runs of the shell are not
part of this change.

## What a host is told

The id, the product name, the vendor and the feature list are the constants
in `crates/lethalis-plugin/src/identity.rs`. That file is the only Rust copy.
The shell builds the CLAP descriptor from those constants. The features are
announced in the stored order: `instrument`, `synthesizer`, `stereo`.

The main thread reports:

- one stereo output, marked as the main port, and no audio input
- one note input and no note output

The note input prefers the CLAP dialect and supports only that dialect.
The MIDI dialect is not advertised, so a later clap-wrapper build does not
grow a per-channel MIDI parameter bank from this port.

`process` queues note-on, note-off, and gain automation onto the host
boundary and calls [`SineRenderer::process`](../../crates/lethalis-engine/src/render.rs).
The engine applies a sample-accurate gain inside the block and does not
write it back to its atomic. When the block ends, the shell stores the last
automated gain with `Host::set_gain` and `SineRenderer::set_gain_base`, so
the next block and `save` both see it. The voice count copied onto the
shared state is the engine's `VoiceCountSnapshot`.

One parameter is registered: id `0`, name `Gain`, range `0..=1`, default
`0.8`. Macro ids `1..=16` and slot ids `0x0001_0000` through
`0x0001_0000 + 511` are not registered. That id is a skeleton constant.
ADR-0008 replaces the list before a public build.

State `save` and `load` run on the main thread. The bytes are schema v0,
produced and parsed by `SineRenderer`. `load` does not run on the audio
thread. The live engine copies the restored base into its atomic at the
start of the next block.

An idle block, with no note, is silence and returns `Sleep`. A sounding
voice returns `Continue`. The callback does not allocate: the queues and
the interleaved buffer are reserved in `activate`. If the callback panics,
`catch_audio_panic` fills the buffer with silence and the panic does not
reach the host. Descriptor strings are allocated when the entry loads, on
the main thread.

The note input still prefers the CLAP dialect and supports only that
dialect. `CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS` is not set, and the
`PluginAsVST3` mask is not registered. clap-wrapper is not built.

## Editor

The main thread implements clack's GUI extension. The preferred API is an
embedded window: X11 on Linux, Win32 on Windows, Cocoa on macOS. A floating
window is refused, and so is Wayland. `get_size` is
[`lethalis_gui::surface`] of the skeleton at the scale the host set, which
starts at 1. `set_parent` opens that editor with `iced_baseview` 0.6 on
`baseview` 0.4.1, using `raw-window-handle` 0.6 to take the host parent.
`nice-plug-iced` is not a dependency. `lethalis-gui` does not name clack,
baseview, or `iced_baseview`. The `iced_baseview` dependency leaves its
default features off. `crisp` and `web-colors` change the pixels the
headless cable test samples, once Cargo unifies features across the
workspace.

The present mode is `AutoNoVsync`. Editor settings set vsync off, and
`iced_baseview` forces that flag off before the wgpu renderer is built.
`iced_wgpu` 0.14 maps the flag to `AutoNoVsync`. The glue does not read an
environment variable to choose the mode. The released compositor can still
apply one if it is set when the window opens; this crate does not look the
name up, and it does not branch on it. On a child window that mode can fall
through to a blocking `Fifo` acquire. The idle poll interval is one second,
not 1/60 s, so that acquire is not a frame clock on the host UI thread. A
poll that arrives sooner than the editor's 60 Hz gate still does not move
that clock. Host damage draws from the host's own paint and does not wait
for the poll.

On Windows, baseview 0.4.1 creates the child as `WS_CHILD` with no clip
styles, and its `WM_PAINT` handler returns without clearing an empty update
region. The plugin sets `WS_CLIPSIBLINGS` and `WS_CLIPCHILDREN` on that
child, sets `WS_CLIPCHILDREN` on the parent, and sends an empty paint to
`DefWindowProc`. A paint that has a rectangle is forwarded to baseview.
baseview is not patched. The live window is still the text column
("Lethalis", the gain, the voice count). The knob, the meter, and the cable
are drawn by the headless `lethalis_gui::draw` path.

`create` does not open a display. The window is created in `set_parent` and
shown with `show`. A test that parents a real X11 window runs only when
`DISPLAY` is set. The headless editor test does not open a window, so it
passes when `DISPLAY` is unset.

## Build

```sh
cargo build --locked --package lethalis-plugin --lib
cargo xtask bundle
cargo xtask wrap
```

On Linux that writes `target/debug/liblethalis_plugin.so` and copies it to
`target/debug/Lethalis.clap`. The file name is `identity::FILE_CLAP`. The
command checks that name and fails if the written file has another one.
The copy is the whole cdylib, which registers the GUI extension, so the
bundle includes the editor. The command refuses the copy unless it contains
the editor's embedded-window message. `bundle` does not run Cargo itself. Linux has
no bundle id; the file is the cdylib. macOS writes a `Lethalis.clap`
directory whose `Info.plist` identifier is `identity::BUNDLE_ID_CLAP`
(`com.nerpson.lethalis.clap`). Windows copies the dll to the same file
name. This repository does not install the copy into a host scan folder.
`tools/ci-linux.sh` builds the cdylib, runs `bundle`, and checks the copy.
It then runs `cargo xtask wrap`, which writes `Lethalis.vst3` and the
`Lethalis` standalone and starts that standalone. No audio device still
counts as a start. A missing display does not: the wrapper opens an X11
window, so the CI job uses Xvfb.

## Validators

The same Linux job then runs the released checkers, and it does not sign
the bundles. clap-validator 0.3.2 must report zero failures. Skipped
preset-discovery tests are expected, because this plugin has no preset
factory. pluginval 1.0.4 runs at strictness 10 and opens the editor whilst
processing. Steinberg's validator is built from the VST3 SDK `wrap`
already fetched and run on the `Lethalis.vst3` directory. pluginval
1.0.4's `--vst3validator` flag is not used: on Linux that release passes
the `.so` inside the bundle, and the validator rejects the file. The job
does not download the SDK again.

## Windows x64

`tools/ci-windows-x64.sh` is a separate job. It cross-compiles the cdylib
with cargo-xwin 0.25.0 (`clang-cl` from Clang 19, and the xwin SDK) and the same
unmodified clap-wrapper tag, then writes `dist/windows-x64`. The module
is checked on Linux: PE x64, `GetPluginFactory`, the processor id, and
not the edit controller id. The folder is `x86_64-win` only. The
standalone is not built for that target. The Linux validators do not
run on that Windows bundle.

## Tests

```sh
cargo test --locked --package lethalis-plugin --test sine_gain
cargo test --locked --package lethalis-plugin --test audio_panic
cargo test --locked --package lethalis-plugin --test clap_load
cargo test --locked --package lethalis-plugin --test gui
cargo test --locked --package lethalis-plugin --test dependencies
cargo test --locked --package lethalis-plugin --doc
```

`sine_gain` was written first. Before this wiring, the stepped block stayed
silent and the parameter extension was missing. `catch_audio_panic` and
`SineRenderer::set_gain_base` were not defined. That red commit is the
parent of the implementation.

`sine_gain` plays note 69 with the gain at 0 until sample 64 and at 1 after
it, checks both channels, saves schema v0, forces the gain to 0, loads, and
checks that the held note sounds again. The debug run wraps `process` in
`assert_no_alloc`. `audio_panic` panics inside the wrapper and checks that
the buffer is silence and the panic does not escape. `clap_load` still
checks the id, the features, and an idle block.
