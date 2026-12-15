<!--
SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
SPDX-FileCopyrightText: 2026 The Lethalis contributors

SPDX-License-Identifier: GPL-3.0-or-later
-->

# Lethalis

[![pipeline status](https://gitlab.com/Nerpson/lethalis/badges/develop/pipeline.svg)](https://gitlab.com/Nerpson/lethalis/-/commits/develop)

Lethalis is a software synthesizer by [Nerpson](https://gitlab.com/Nerpson):
CLAP, VST3, Audio Unit and a standalone app, written in Rust. Unlimited
modules, modulation drawn as cables.

This tree builds, tests and lints. The CLAP loads in-process, plays the
eight-voice sine, and saves the gain as schema v0. A host can parent the
iced editor; without a display that window is not opened.
[`lethalis-dsp`](crates/lethalis-dsp) renders the voices.
[`lethalis-engine`](crates/lethalis-engine) mixes them from the host's notes
and gain without allocating. `cargo xtask wrap` projects that CLAP to
a Linux VST3 and a standalone app. Linux CI also publishes a Windows x64
`Lethalis.vst3` folder bundle. Audio Unit is not built.

Copyright (C) 2026 Nicolas Jullien and the Lethalis contributors.
Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

## Workspace

| Crate | Responsibility |
| --- | --- |
| `lethalis-simd` | `f32` SIMD facade. The only crate that will name a SIMD library. |
| `lethalis-dsp` | Oscillators, filters, envelopes. `no_std`, no I/O, no threads. |
| `lethalis-patch` | Patch model, presets, schema versions, undo. `unsafe` is forbidden. |
| `lethalis-host` | Host boundary: sample-accurate notes, one gain, an opaque state blob, a voice-count snapshot, and a test double. |
| `lethalis-engine` | Compile a patch, swap it at a block boundary, run the voices. |
| `lethalis-assets` | Wavetable and sample import. Off the audio thread. |
| `lethalis-widgets` | Editor widgets, the modulation-cable layer, and a headless iced frame. |
| `lethalis-gui` | The editor. `unsafe` is forbidden. Does not depend on the engine. |
| `lethalis-plugin` | CLAP cdylib on clack. The only crate that depends on the plugin framework. |
| `xtask` | `cargo xtask check-deps`, `cargo xtask bundle` (writes `Lethalis.clap`), `cargo xtask wrap` (Linux VST3 and standalone), and `cargo xtask wrap-windows` (Windows x64 VST3). |

Edges that exist today: dsp → simd; engine → dsp, patch, host; assets →
patch; gui → widgets, patch, host; plugin → engine, host, gui, assets. Nothing
else in the workspace depends on `lethalis-plugin`. `cargo xtask check-deps`
fails the build if a crate grows an edge that is not in that list.

Permanent host identifiers (CLAP id, Audio Unit codes, VST3 class ids, data
directories) live in `lethalis-plugin` and are recorded in
[ADR-0003](docs/adr/0003-plugin-ids-and-naming.md). The CLAP shell reads
them from there. How the shell is built, and what a host hears today, are
in [the developer note](docs/dev/clap-shell.md) and
[the loading note](docs/manual/loading.md).

## Build

The pinned toolchain is [1.100.1](rust-toolchain.toml), with rustfmt and Clippy.

```sh
rustup show
cargo test --workspace --all-targets
cargo test --workspace --doc
cargo xtask check-deps
```

The Linux CI script also runs formatting, Clippy, cargo-deny and REUSE:

```sh
bash tools/ci-linux.sh
```

`lethalis-widgets` draws one iced frame on wgpu's software adapter, with no
window. The test checks the frame size and the clear colour. A target with a
zero side is refused before a device is created. One cable in that frame is a
32-segment cubic bezier that sags downward and fades around the cursor. The
fade radii are 24 and 96 logical pixels, multiplied by the viewport scale.
Linux needs lavapipe:

```sh
sudo apt install mesa-vulkan-drivers
```

Windows uses WARP. macOS has no wgpu software adapter, so that test does not
draw a frame there. The renderer uses the system font. Inter is not bundled.
GitLab installs `mesa-vulkan-drivers` in `tools/ci-linux.sh`. A knob in
this crate eases to a new value over 200 ms, cubic in-out.

`VoiceMeter` paints how many voices are sounding against a capacity the
caller passes. The skeleton editor uses eight. A larger count is clamped.
That editor, in `lethalis-gui`, shows the knob, the meter, and one cable
between two dummy ports. A knob message stores the gain and a telemetry
message stores the voice count. The physical surface is the logical parent
times the scale; a zero or negative parent has no surface. Wakes faster
than 60 Hz do not draw.

cargo-deny 0.22.2 and reuse 6.3.0 are installed by that script on GitLab.
Install the same versions locally if you want to run it. See
[CONTRIBUTING.md](CONTRIBUTING.md).

Windows x64, Windows ARM64 and macOS run on a public GitHub mirror, not on
GitLab minutes. The decision is [ADR-0009](docs/adr/0009-ci-topology.md). The
mirror itself is created by hand:
[docs/dev/github-mirror.md](docs/dev/github-mirror.md).

## Contributing

Contributions are welcome under the same licence. Commits need a
[Developer Certificate of Origin](https://developercertificate.org/) sign-off
(`git commit -s`) and a [Conventional Commit](https://www.conventionalcommits.org/)
message. The flow and the checks are in [CONTRIBUTING.md](CONTRIBUTING.md).
Architecture decisions go in [docs/adr/](docs/adr/template.md).

## Documentation

- [Contributing](CONTRIBUTING.md)
- [Architecture decisions](docs/adr/template.md)
- [Repository settings](docs/dev/repository-settings.md)
- [GitHub mirror](docs/dev/github-mirror.md)
- [Phase 1 host matrix](docs/qa/host-matrix.md)
- [CLAP shell](docs/dev/clap-shell.md)
- [Loading the plugin](docs/manual/loading.md)
