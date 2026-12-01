# Plugin-framework spike

Throwaway comparison for ADR-0002 (`#2`). This branch is not merged.

The same instrument is built three times: an 8-voice sine, one `Gain` parameter in `0..=1` (default `0.25`, no smoothing), a persisted slot label, and an empty editor. Identifiers are throwaway (`com.nerpson.lethalis.spike.*`) and are not the product ids.

| Tree | Framework | Formats built on this Linux VM |
|---|---|---|
| `nice-plug/` | nice-plug 0.4.2 (ISC) | CLAP, VST3, standalone |
| `clack/` | clack 0.2.0 (MIT OR Apache-2.0) | CLAP. VST3 and standalone come from clap-wrapper 0.18.0 around that `.clap` |
| `truce/` | truce 7.0.2 (`LicenseRef-TruceLicense-1.0`) | CLAP, VST3, standalone. The `au` feature typechecks here; the AU entry is compiled only on macOS and iOS |
| `probe/` | clack-host 0.2.0 | Loads each `.clap` and checks audio, automation, tuning and state |

## What was run here (Linux x64, 2026-12-01)

Rust 1.100.1. No sound device, so standalone audio was not heard.

Headless probe at 48 kHz, one voice, note 69, gain stepped from 0 to 1 at sample 64, then a CLAP note-expression tuning of +12 semitones:

| Plugin | Sample-accurate step | Note | Tuning ratio | State restore |
|---|---|---|---|---|
| nice-plug | pass (peak &lt; 0.02 then &gt; 0.2) | pass | 2.027 | pass (91 bytes) |
| clack | pass | pass | 2.027 | pass (15 bytes) |
| truce | pass (`min_subblock_samples = 1`) | pass | 2.027 | pass (97 bytes) |

`clap-validator` 0.3.2, zero failures:

| Plugin | Result |
|---|---|
| nice-plug | 21 run, 18 passed, 3 skipped (no preset-discovery factory) |
| clack | 21 run, 18 passed, 3 skipped (same) |
| truce | 21 run, 20 passed, 1 skipped (value/text round-trip not implemented on every parameter) |

`pluginval` 1.0.4, strictness 10, in-process, editor opened while processing: **SUCCESS** for the nice-plug VST3, the truce VST3, and the clap-wrapper VST3 of the clack plugin. pluginval skipped Steinberg's own validator because this binary does not ship it and `--vst3validator` was not set. There is no `auval` on Linux.

Release `.so` sizes: clack 573 KiB (CLAP only), nice-plug 3.1 MiB (CLAP+VST3), truce 11 MiB (CLAP+VST3 and the GUI stack, including wgpu), clap-wrapper VST3 module 930 KiB plus the 573 KiB `.clap` it loads.

clack's in-crate tests show a live rename: the gain parameter's name becomes `Osc 1 · Wavetable Pos` and the host receives `CLAP_PARAM_RESCAN_INFO`. nice-plug 0.4.2 and truce 7.0.2 have no public setter and their wrappers only rescan values.

clap-wrapper's AUv2 target is inside `if(APPLE)`. On Linux, `-DCLAP_WRAPPER_BUILD_AUV2=ON` is ignored (CMake: manually-specified variable was not used) and no `.component` is produced.

## Build

```sh
# nice-plug and clack
cargo build --release --manifest-path spike/nice-plug/Cargo.toml
cargo build --release --manifest-path spike/clack/Cargo.toml
cargo test --release --manifest-path spike/clack/Cargo.toml

# truce's VST3 shim needs a C++ standard library, and rust-lld needs the
# unversioned libstdc++ that lives next to g++.
export CXX=g++ CC=gcc
export RUSTFLAGS="-L /usr/lib/gcc/x86_64-linux-gnu/13"
cargo test --release --manifest-path spike/truce/Cargo.toml --lib
cargo build --release --manifest-path spike/truce/Cargo.toml

# clap-wrapper 0.18.0 around the clack .clap (VST3 + standalone).
# AUv2 is not a Linux target; see the note above.
cmake -S /path/to/clap-wrapper -B build -G Ninja \
  -DCLAP_WRAPPER_DOWNLOAD_DEPENDENCIES=ON \
  -DCLAP_WRAPPER_OUTPUT_NAME=LethalisSpikeClack \
  -DCLAP_WRAPPER_BUILD_STANDALONE=ON \
  -DCLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS=ON
cmake --build build
# The wrapper loads LethalisSpikeClack.clap from CLAP_PATH.
```

Copy each `lib*.so` to `Name.clap`, and to `Name.vst3/Contents/x86_64-linux/Name.so`, then:

```sh
cargo run --release --manifest-path spike/probe/Cargo.toml -- nice-plug Name.clap
clap-validator validate Name.clap
pluginval --strictness-level 10 Name.vst3
```
