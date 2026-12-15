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

`SilentAudio::process` writes `0.0` into every output channel, for both
32-bit and 64-bit buffers. It does not read the event list, so a note does
not change the buffer. It returns `Sleep`: nothing is sounding and there is
no tail, so the host may stop calling until the next event. The buffer for
the block is still silence. The callback does not allocate or lock.
Descriptor strings are allocated when the entry loads, on the main thread.

The sine renderer in `lethalis-engine` is not called. Wiring it is a later
change.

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
cargo test --locked --package lethalis-plugin --test clap_load
cargo test --locked --package lethalis-plugin --test dependencies
cargo test --locked --package lethalis-plugin --doc
```

`clap_load` was written first. Before the shell, it did not compile:
`LethalisPlugin` did not implement `DefaultPluginFactory`. At the same
point `dependencies` failed because clack 0.2.0 was not yet a normal
dependency. The parent of the implementation commit is that red run.

`clap_load` reads the id `com.nerpson.lethalis` and the three features from
the loaded plugin, checks the ports, and processes a block that starts as
`0.25` plus a note-on for note 69. Both channels come back as `0.0`, and a
second block stays there. A 64-bit block does the same. In a debug test the
`process` call is wrapped in `assert_no_alloc`, and the violation count does
not move. A `Box` inside the same guard does move it, so a silent guard
cannot hide an allocation. Release tests still check the silence. The guard
crate is a dev-dependency, so a debug or release build of the cdylib does
not link it.
