---
status: proposed
date: 2026-12-01
decision-makers: Nicolas Jullien
consulted: the Phase 0 framework spike
informed: Lethalis contributors
---

<!--
SPDX-License-Identifier: GPL-3.0-or-later
SPDX-FileCopyrightText: 2026 Nicolas Jullien
-->

# Use clack for CLAP, and clap-wrapper for VST3, AUv2 and standalone

## Context and Problem Statement

Lethalis needs one Rust plugin shell that exports CLAP, VST3 and a standalone app on Linux, Windows (x64 and ARM64) and macOS, plus AUv2 for Logic. The engine and the GUI must not depend on that shell. The host-slot pool needs stable parameter ids whose display names can change while the plugin is active (`RESCAN_INFO` on CLAP, `restartComponent(kParamTitlesChanged)` on VST3, and the AU parameter-info notification). The editor will be iced in a baseview child window. Automation is sample-accurate. Note expressions and MPE (per-note pitch, pressure and timbre) are in v1. Dependencies must fit GPL-3.0-or-later and the licence allow-list.

Which framework do we build `lethalis-plugin` on?

The evidence is the spike on `spike/plugin-framework` (commit `da8c46eb`, not merged). It builds the same instrument three times: an 8-voice sine, one `Gain` in `0..=1`, a persisted label, and an empty editor. This VM is Linux x64 only. Nicolas chose clack plus clap-wrapper on 2026-12-01, after a first draft of this ADR had recommended nice-plug. This record stays **proposed** until the same plugin has run on Windows and macOS CI. What those runs still have to cover is under [Confirmation](#confirmation).

## Decision Drivers

* CLAP, VST3 and standalone on Linux now; AUv2 on macOS without a second plugin implementation.
* Stable parameter ids, and a way to change the display name of a live parameter. That is what the 512 host slots need.
* Sample-accurate automation, note expressions, and a path to MPE that does not add thousands of visible parameters.
* An editor hook the host parents, with a baseview window and iced 0.14.
* A licence `cargo deny` can accept, and a maintenance load one person can carry.
* Only `lethalis-plugin` may depend on the framework.

## Considered Options

* clack 0.2.0 for the native CLAP, and clap-wrapper 0.18.0 for VST3, AUv2 and standalone.
* nice-plug 0.4.2 for CLAP, VST3 and standalone, and clap-wrapper 0.18.0 for AUv2.
* truce 7.0.2 for every format, including AU.

## Decision Outcome

Proposed option: "clack for the native CLAP, and clap-wrapper for VST3, AUv2 and standalone", because it is the only option that can rename a live parameter without a framework patch, and the wrapped VST3 passed the same Linux `pluginval` run as the native shells. Nicolas chose it over patching nice-plug. It is not accepted until Windows and macOS CI have run the checks in [Confirmation](#confirmation).

One CLAP implementation is the plugin. clap-wrapper loads that `.clap` and projects it. `lethalis-engine` and `lethalis-gui` still see only a `HostBridge`.

### What lethalis-plugin owns

clack is a safe CLAP binding, not a synth framework. These pieces are ours. The crates named next to them already carry the host-facing half.

* **Parameters.** `clack-extensions` 0.2 (`PluginParams`, `HostParams::rescan`) is the CLAP vtable: count, info, value, text conversion, flush, and `CLAP_PARAM_RESCAN_INFO`. We own the objects behind it: stable `u32` ids, a 0–1 plain value, a `String` display name that can change on the main thread, hidden and automatable flags, and per-sample smoothing. There is no derive macro. A small type in `lethalis-plugin` is enough. The spike's in-process test renames Gain to `Osc 1 · Wavetable Pos` and the host records `RESCAN_INFO`.
* **State.** `clack-extensions` `PluginState` is a byte stream (`save` / `load`). The bytes are the patch document. `serde`, and later `lethalis-patch`, carry the schema. The spike round-tripped a 15-byte blob (gain plus a label) through that extension.
* **Note expressions, polyphonic modulation, and MPE.** `clack-plugin` already decodes `NoteExpression` events (volume, pan, tuning, vibrato, expression, brightness, pressure) and note on/off at a sample offset. We own the voice mapping. clap-wrapper forwards VST3 note expressions when built with `CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS=ON`, or when the plugin implements clack's `PluginAsVST3` mask. `CLAP_EVENT_PARAM_MOD` per note id is the polyphonic modulation event; we apply it in `process`. Do not advertise the CLAP MIDI dialect. clap-wrapper then adds a visible per-channel MIDI parameter bank, and those parameters are not hidden. Channel pitch-bend and CC on VST3, if a host will not send them as note expressions, are a few parameters we declare ourselves.
* **Editor glue for iced_baseview.** `iced_baseview` 0.6 runs an iced 0.14 program in a `baseview` 0.4 window. clack's `PluginGui` is the handshake (which API, `set_parent`, size, scale, show, hide) for X11, Win32 and Cocoa. We own the code that turns the host parent into a baseview parent and drives the iced loop. `raw-window-handle` 0.6 is the handle type both sides use. `nice-plug-iced` 0.5.0 (`create_iced_editor`) is the reference for that glue, not a dependency. The spike's validated editor was an empty X11 child, not iced. ADR-0005 compiles the iced program.

`clap-sys` 0.5 sits under clack. clap-wrapper 0.18.0 (MIT, the same route Surge XT ships) builds the VST3, the AUv2 `.component` on Apple, and the standalone (RtAudio/RtMidi; JACK and ALSA on Linux). The CMake build stays in `xtask` / `wrappers/clap-wrapper`. Copying the `.so` to a `.clap` is a few lines in `xtask`; there is no `cargo-nice-plug` bundler.

### Consequences

* Good, because live titles work on the CLAP we write, and clap-wrapper 0.18.0 already turns `RESCAN_INFO` into VST3 `kParamTitlesChanged` and into AU `ParameterInfo`, `ParameterList` and `ClassInfo` notifications.
* Good, because ISC/MIT dependencies stay on the allow-list, and only `lethalis-plugin` links clack and the wrapper.
* Bad, because parameters, smoothing, the state schema, note-expression mapping and the iced_baseview parent glue are code we maintain. The spike's CLAP is about 600 lines for a sine and an empty window; the product shell is larger, and it is still one crate.
* Bad, because clack 0.2.0 has had no commits since its 2026-09-12 release, and the API is still allowed to break. The `HostBridge` boundary is what keeps a break inside `lethalis-plugin`.
* Bad, because AUv2, `auval`, Steinberg's validator, and every DAW are still untested. This ADR is not accepted until the [Confirmation](#confirmation) list has run.

### Confirmation

Checked on this Linux x64 VM (Rust 1.100.1, no audio device), 2026-12-01. Commands and the raw notes are in `spike/README.md` on `spike/plugin-framework`.

The headless probe (48 kHz, note 69, gain from 0 to 1 at sample 64, then a CLAP note-expression tuning of +12 semitones) passed for all three shells. The tuning ratio was 2.027. State save, a forced gain of 0, and restore brought the note back.

| Check | clack 0.2.0 + clap-wrapper 0.18.0 | nice-plug 0.4.2 | truce 7.0.2 |
|---|---|---|---|
| CLAP `.so` | 573 KiB | 3.1 MiB (also exports VST3) | 11 MiB (also exports VST3) |
| VST3 bundle | wrapper module, 930 KiB, loads the `.clap` | native | native |
| Standalone | wrapper binary starts, then reports no audio device | `--help` works (JACK, ALSA, dummy) | `--help` works; `--headless` exits, no audio device |
| `clap-validator` 0.3.2 | 18 passed, 3 skipped, 0 failed | 18 passed, 3 skipped, 0 failed | 20 passed, 1 skipped, 0 failed |
| `pluginval` 1.0.4, strictness 10 | SUCCESS on the wrapped VST3; editor opened while processing | SUCCESS; editor opened while processing | SUCCESS; editor opened while processing |
| Live parameter title | yes, in-process test | no public API | no public API (`&'static str` names) |
| Sample-accurate gain step | events applied at their sample offset | `SAMPLE_ACCURATE_AUTOMATION`, `SmoothingStyle::None` | pass with `min_subblock_samples = 1` (crate default is 32) |
| Note expression +12 semitones | `NoteExpression` tuning | `NoteEvent::PolyTuning` | `PerNotePitchBend` (`midi2 = true`) |
| Empty editor pluginval opened | X11 child from `PluginGui` | baseview window | empty `GridLayout` on `truce-gui` / `baseview-truce` 0.2.1 |

The three skipped clap-validator tests on clack and nice-plug are the preset-discovery factory, which we do not need. truce skipped value/text round-trip.

`pluginval` did not run Steinberg's validator: 1.0.4 skips it unless `--vst3validator` points at the SDK binary, and that binary is not in the pluginval archive. `auval` does not exist on Linux.

AUv2 was not built. In clap-wrapper 0.18.0 the AUv2 target sits inside `if (APPLE)`. Configuring with `-DCLAP_WRAPPER_BUILD_AUV2=ON` on Linux warns that the variable is unused and writes no `.component`. truce's `au` feature typechecks on Linux; `export_au!` is `cfg`'d to macOS and iOS, and `build.rs` returns before compiling the Objective-C shim.

This ADR becomes **accepted** only after all of the following, on the GitHub mirror's Windows and macOS runners. None of it has run.

* `clap-validator` 0.3.2 and `pluginval` 1.0.4 at strictness 10 on Windows x64, Windows ARM64 and macOS, with `--vst3validator` set to Steinberg's validator, on the clack CLAP and on the clap-wrapper VST3.
* The clap-wrapper AUv2 `.component` (Xcode, AudioUnitSDK) and `auval` / pluginval's AU run on macOS.
* Native Arm64 and Arm64EC load of that VST3 and CLAP on `windows-11-arm`. Packaging (Arm64X or separate binaries) stays in ADR-0004.
* Editor open on those OS builds. Resize and HiDPI stay in ADR-0005. The Linux run only showed that pluginval can open the empty X11 window.
* A real host matrix after that: FL Studio, Ableton Live, Bitwig, REAPER and Cubase on Windows x64. Logic is for beta testers (no Mac). Whether a host redraws a renamed lane is ADR-0008. A `RESCAN_INFO` from us is not the same as the lane changing.
* Standalone playback on a machine with an audio device. This VM has none.

## Pros and Cons of the Options

### clack, with clap-wrapper for VST3, AUv2 and standalone

clack 0.2.0 is MIT OR Apache-2.0, MSRV 1.85, released 2026-09-12. Twenty-three commits since 2026-06-01, and none after that release. Its README points most plugin authors at nice-plug. clap-wrapper 0.18.0 is MIT, released 2026-11-19, with at least 100 commits since 2026-06-01. The VST3 SDK it fetched here is 3.8.0 (MIT).

* Good, because live titles work without forking a framework, which is why this option was chosen. clap-wrapper forwards `RESCAN_INFO` to VST3 and AU.
* Good, because the wrapped VST3 passed the same `pluginval` strictness 10 run as the native shells, including opening the editor. One CLAP is the whole plugin.
* Good, because the note-expression path is either `CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS` or clack's `PluginAsVST3` mask. The spike advertised the CLAP note dialect only, so the wrapped VST3 did not grow the wrapper's per-channel MIDI parameter bank.
* Bad, because we own parameters, smoothing, state layout, note-expression mapping and the iced_baseview glue, as listed above.
* Bad, because clack has been quiet since 0.2.0 and may still break its API.
* Neutral, because the 573 KiB CLAP is the smallest binary. The wrapper adds a 930 KiB VST3 that loads it, plus a CMake step on the release build for VST3 and standalone as well as AU.

### nice-plug for CLAP, VST3 and standalone, clap-wrapper for AUv2

nice-plug 0.4.2 is ISC, MSRV 1.88, and calls itself experimental. Released 2026-09-14. Commits since then are the baseview 0.4.1 / egui 0.37 update (2026-10-18) and a typo fix (2026-10-31). The first draft of this ADR recommended it. Nicolas rejected that in favour of not patching it.

* Good, because parameters, stable string ids, `#[persist]`, smoothing, `SAMPLE_ACCURATE_AUTOMATION`, CLAP polyphonic modulation, note expressions (`PolyTuning` and the rest) and `INoteExpressionController` are already there. `nice-plug-iced` 0.5.0 implements the editor trait on `iced_baseview` 0.6. The standalone CLI (JACK, ALSA, dummy) works. ISC is on the allow-list. The VST3 bindings are the `vst3` crate (MIT OR Apache-2.0).
* Bad, because a live title is not in the public API. The name is a private `String`, and the wrappers only rescan values (`CLAP_PARAM_RESCAN_VALUES`, VST3 `kParamValuesChanged`). The host-slot pool would start with a fork or an upstream patch. That is the reason this option was not chosen.
* Bad, because `MidiConfig::MidiCCs` registers `130 * 16` VST3 parameters (2,080). Per-note expressions do not need that flag. Channel pitch-bend on VST3 does, unless we add a hidden proxy ourselves.
* Neutral, because it is 0.4.x with a small team. The spike still shows it passes the Linux checks, so it remains a fallback if clack's API becomes more expensive than the patch we declined.

### truce for every format

truce 7.0.2 was published 2026-11-30 (7.0.0 landed 2026-11-27). The repository was created 2026-03-22 and is already at major version 7. At least 100 commits since 2026-09-01. MSRV 1.95. It passed the same Linux checks. AU v2 and v3 are in `truce-au`, behind macOS and iOS `cfg`s.

* Good, because CLAP, VST3, standalone and AU come from one Rust codebase, and the Linux checks passed.
* Good, because VST3 MIDI uses hidden proxy parameters (`kIsHidden`, ids from `1 << 25`, 130 controllers by 16 channels) instead of listing them as plugin parameters. That shape fits the host-slot pool.
* Good, because `truce-iced` and `truce-gui` exist, and pluginval opened the spike's empty grid.
* Bad, because the licence is `LicenseRef-TruceLicense-1.0`: MIT or Apache-2.0, plus a rider that needs written permission to resell truce as a commercial framework or framework service. Section 2.2 says an audio plug-in is not that offering. The rider is still an extra restriction, it is not an OSI id, and it is not on the allow-list. `cargo deny` rejects it. GPL-3 section 7 does not allow further restrictions; whether this rider is one of them does not have to be settled, because clack and clap-wrapper are plain MIT.
* Bad, because display names are `&'static str` and the CLAP wrapper only sends `CLAP_PARAM_RESCAN_VALUES`. Same hole as nice-plug, without a `String` already behind the name.
* Bad, because the default automation chunk is 32 samples. The spike set `min_subblock_samples` to 1 to pass the sample-accurate probe. Leaving the default coalesces a move inside those 32 samples.
* Bad, because v7 was days old on the day of the spike, the MSRV is 1.95, the empty-editor binary is 11 MiB (the GUI crate still linked wgpu), and the windowing crate is `baseview-truce` 0.2.1 rather than baseview 0.4.
* Neutral, because VST2 is optional and described as clean-room. We still do not ship VST2.

## More Information

* Spike branch: `spike/plugin-framework`, commit `da8c46eb`. It is not merged. Its plugin ids are not the product ids; those stay in ADR-0003.
* Issue: `#2`. Merge request: `!2`, left open while this ADR is proposed.
* First draft (same day) recommended nice-plug plus a title-change patch. Nicolas chose clack plus clap-wrapper instead.
* Accept this ADR after the Windows and macOS CI list above is green. Revise it if a host or `auval` fails in a way the wrapper cannot absorb. truce comes back only if its licence is accepted onto the allow-list and live titles exist.
* ADR-0008 tests whether hosts honour the rename. It builds on this shell; it does not choose the framework again.
