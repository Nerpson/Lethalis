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
still proposed. A green test here does not accept that ADR. clap-wrapper is
not built, so there is no VST3, Audio Unit, or standalone app yet. Windows
and macOS runs of the shell are not part of this change.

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

## Build

```sh
cargo build --locked --package lethalis-plugin --lib
```

On Linux that writes `target/debug/liblethalis_plugin.so`. A host scan wants
the file name from `identity::FILE_CLAP`, which is `Lethalis.clap`. Copy the
shared library to that name. This repository does not install the copy.
`tools/ci-linux.sh` builds the cdylib and checks that `clap_entry` is in it.
Windows and macOS builds of the same library are not run here.

## Tests

```sh
cargo test --locked --package lethalis-plugin --test sine_gain
cargo test --locked --package lethalis-plugin --test audio_panic
cargo test --locked --package lethalis-plugin --test clap_load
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
