---
status: accepted
date: 2026-12-01
decision-makers: Nicolas Jullien
consulted: the Phase 0 framework spike
informed: Lethalis contributors
---

<!--
SPDX-License-Identifier: GPL-3.0-or-later
SPDX-FileCopyrightText: 2026 Nicolas Jullien
-->

# Use nice-plug for CLAP, VST3 and standalone, and clap-wrapper for AUv2

## Context and Problem Statement

Lethalis needs one Rust plugin shell that exports CLAP, VST3 and a standalone app on Linux, Windows (x64 and ARM64) and macOS, plus AUv2 for Logic. The engine and the GUI must not depend on that shell. The host-slot pool needs stable parameter ids whose display names can change while the plugin is active (`RESCAN_INFO` on CLAP, `restartComponent(kParamTitlesChanged)` on VST3, and the AU parameter-info notification). The editor will be iced in a baseview child window. Automation is sample-accurate. Note expressions and MPE (per-note pitch, pressure and timbre) are in v1. Dependencies must fit GPL-3.0-or-later and the licence allow-list.

Which framework do we build `lethalis-plugin` on?

The evidence is the spike on `spike/plugin-framework` (commit `da8c46eb`, not merged). It builds the same instrument three times: an 8-voice sine, one `Gain` in `0..=1`, a persisted label, and an empty editor. This VM is Linux x64 only. What still needs Windows or macOS is listed under [Confirmation](#confirmation).

## Decision Drivers

* CLAP, VST3 and standalone on Linux now; AUv2 on macOS without a second plugin implementation.
* Stable parameter ids, and a way to change the display name of a live parameter. That is what the 512 host slots need.
* Sample-accurate automation, note expressions, and a path to MPE that does not add thousands of visible parameters.
* An editor hook the host parents, with a baseview window and a published iced adapter.
* A licence `cargo deny` can accept, and a maintenance load one person can carry.
* Only `lethalis-plugin` may depend on the framework.

## Considered Options

* nice-plug 0.4.2 for CLAP, VST3 and standalone, and clap-wrapper 0.18.0 for AUv2.
* clack 0.2.0 for the CLAP, and clap-wrapper 0.18.0 for VST3, AUv2 and standalone.
* truce 7.0.2 for every format, including AU.

## Decision Outcome

Chosen option: "nice-plug for CLAP, VST3 and standalone, and clap-wrapper for AUv2", because it is the only option that passed the same Linux checks as the others and already implements the parameter, state, note-expression and editor surface we would otherwise write, under ISC and MIT.

The host-slot rename is not in nice-plug 0.4.2. Before that pool is implemented, `lethalis-plugin` carries a small patch (or an upstream change) that can set a parameter's display name and request `CLAP_PARAM_RESCAN_INFO` and VST3 `kParamTitlesChanged`. clap-wrapper 0.18.0 already turns `RESCAN_INFO` into `kParamTitlesChanged` and into AU `ParameterInfo` / `ParameterList` / `ClassInfo` notifications, which is why the AU path stays on the wrapper. clack proved the CLAP half of that call on this machine: its test renames Gain to `Osc 1 · Wavetable Pos` and the host records `RESCAN_INFO`.

### Consequences

* Good, because `lethalis-plugin` is the only crate that links the framework. The engine and the GUI see a `HostBridge`.
* Good, because the Linux spike is green for all three shells, so the fallbacks are real, not paper.
* Bad, because live titles need a patch on top of 0.4.2. The name lives in a private `String` and the wrappers only rescan values (`CLAP_PARAM_RESCAN_VALUES`, VST3 `kParamValuesChanged`).
* Bad, because `MidiConfig::MidiCCs` registers `130 * 16` VST3 parameters (2,080). We do not enable it. Per-note pitch, pressure and timbre go through note expressions, which `MidiConfig::Basic` already delivers. Channel pitch-bend and CC on VST3 need a hidden proxy, the way truce does it, not that bank.
* Bad, because AUv2, `auval`, and every DAW in the host matrix are still untested. See [Confirmation](#confirmation).

### Confirmation

Checked on this Linux x64 VM (Rust 1.100.1, no audio device), 2026-12-01. Details and commands are in `spike/README.md` on `spike/plugin-framework`.

The headless probe (48 kHz, note 69, gain from 0 to 1 at sample 64, then a CLAP note-expression tuning of +12 semitones) passed for all three. The tuning ratio was 2.027. State save, a forced gain of 0, and restore brought the note back.

| Check | nice-plug 0.4.2 | clack 0.2.0 | truce 7.0.2 |
|---|---|---|---|
| CLAP `.so` | yes, 3.1 MiB (also exports VST3) | yes, 573 KiB | yes, 11 MiB (also exports VST3) |
| VST3 bundle | native | clap-wrapper 0.18.0, 930 KiB module | native |
| Standalone binary | `--help` works (JACK, ALSA, dummy) | clap-wrapper binary starts, then reports no audio device | `--help` works; `--headless` exits because this VM has no audio device |
| `clap-validator` 0.3.2 | 18 passed, 3 skipped, 0 failed | 18 passed, 3 skipped, 0 failed | 20 passed, 1 skipped, 0 failed |
| `pluginval` 1.0.4, strictness 10 | SUCCESS, editor opened while processing | SUCCESS for the wrapped VST3, editor opened while processing | SUCCESS, editor opened while processing |
| Live parameter title | no public API | yes, in-process test | no public API (`&'static str` names) |
| Sample-accurate gain step | `SAMPLE_ACCURATE_AUTOMATION` and `SmoothingStyle::None` | events applied at their sample offset | pass with `min_subblock_samples = 1` (the crate default is 32) |
| Note expression +12 semitones | `NoteEvent::PolyTuning` | `NoteExpression` tuning | `PerNotePitchBend` (`midi2 = true`) |
| Empty editor that pluginval opened | baseview child window | X11 child from the CLAP GUI extension | empty `GridLayout` on `truce-gui` / `baseview-truce` 0.2.1 |

The three skipped clap-validator tests on nice-plug and clack are the preset-discovery factory, which we do not need. truce skipped value/text round-trip because that conversion is not implemented for every parameter.

`pluginval` did not run Steinberg's validator: 1.0.4 skips it unless `--vst3validator` points at the SDK binary, and that binary is not in the pluginval archive. `auval` does not exist on Linux.

AUv2 was not built. In clap-wrapper 0.18.0 the AUv2 target sits inside `if (APPLE)`. Configuring with `-DCLAP_WRAPPER_BUILD_AUV2=ON` on Linux warns that the variable is unused and writes no `.component`. truce's `au` feature typechecks on Linux; `export_au!` is `cfg`'d to macOS and iOS, and `build.rs` returns before compiling the Objective-C shim, so this VM produced no AU plug-in.

iced was not linked into the binaries pluginval opened. The hooks that exist, and that a later GUI spike should compile, are:

* nice-plug: `Editor` in nice-plug, implemented by the spike's baseview window. `nice-plug-iced` 0.5.0 (ISC, 2026-10-18, same repository) implements that trait with `create_iced_editor` on `iced_baseview` 0.6 / iced 0.14.
* clack: `PluginGui` only. No baseview or iced crate. We would write that glue, or keep using nice-plug's.
* truce: `Editor` on `truce-core`, plus `truce-iced` and `truce-gui` (baseview-truce, not upstream baseview 0.4).

Still required, on the GitHub mirror's Windows and macOS runners and on a Mac for Logic. None of this was run here:

* `clap-validator` 0.3.2 and `pluginval` 1.0.4 at strictness 10 on Windows x64, Windows ARM64 and macOS, with `--vst3validator` set to Steinberg's validator. On macOS, `pluginval` must also run `auval` on the AUv2 from clap-wrapper.
* The clap-wrapper AUv2 `.component` itself (Xcode, AudioUnitSDK). Load it in Logic.
* Native Arm64 and Arm64EC load of the VST3 and the CLAP on `windows-11-arm`. Packaging (Arm64X or separate binaries) stays in ADR-0004.
* A real host matrix: FL Studio, Ableton Live, Bitwig, REAPER and Cubase on Windows x64, and Logic on macOS. Live renames have to be watched there (ADR-0008). A framework request is not the same as a host redrawing the lane.
* Editor resize and HiDPI on Windows and macOS (ADR-0005). This VM only showed that pluginval can open the empty window on X11.
* Standalone playback on a machine with an audio device. This VM has none.
* Channel pitch-bend and CC on VST3 without `MidiConfig::MidiCCs`, checked in a DAW.

## Pros and Cons of the Options

### nice-plug for CLAP, VST3 and standalone, clap-wrapper for AUv2

nice-plug 0.4.2 is ISC, MSRV 1.88, and calls itself experimental. The 0.4.2 release is 2026-09-14. Commits since then are the baseview 0.4.1 / egui 0.37 update (2026-10-18) and a typo fix (2026-10-31). clap-wrapper 0.18.0 is MIT, released 2026-11-19, with at least 100 commits since 2026-06-01. The VST3 SDK it fetched for this spike is 3.8.0 (MIT). Surge XT ships this wrapper.

* Good, because parameters, stable string ids, `#[persist]`, smoothing, `SAMPLE_ACCURATE_AUTOMATION`, CLAP polyphonic modulation, and CLAP note expressions (`PolyTuning`, `PolyPressure`, `PolyVolume`, and the rest) are already there. The VST3 wrapper implements `INoteExpressionController`.
* Good, because the editor trait is the baseview parent window, and `nice-plug-iced` is the iced adapter on that same trait.
* Good, because the standalone has a real CLI (JACK, ALSA, dummy, devices, tempo) and `pluginval` opened its editor.
* Good, because ISC and MIT are on the allow-list. The VST3 bindings are the `vst3` crate (MIT OR Apache-2.0), not nih-plug's old GPLv3 bindings.
* Bad, because live titles need a patch, as described in the outcome.
* Bad, because it is 0.4.x with a small team. The containment is the single crate plus the clack fallback, which this spike already built and wrapped.
* Neutral, because AUv2 is C++ and CMake, and only on the macOS runner. That cost is the same for the clack option.

### clack, with clap-wrapper for VST3, AUv2 and standalone

clack 0.2.0 is MIT OR Apache-2.0, MSRV 1.85, released 2026-09-12. Twenty-three commits since 2026-06-01, and none after that release. Its own README points plugin authors at nice-plug.

* Good, because the CLAP surface is safe and explicit. The spike's rename test is the one place live titles already work, and clap-wrapper forwards `RESCAN_INFO` to VST3 and AU.
* Good, because the wrapped VST3 passed the same `pluginval` strictness 10 run as the native shells, including opening the editor. The note-expression flag `CLAP_SUPPORTS_ALL_NOTE_EXPRESSIONS` is how the wrapper advertises tuning, pressure, volume, expression, brightness, vibrato and pan. clack also has a `PluginAsVST3` extension for the same mask. The spike CLAP advertises the CLAP note dialect only, so the wrapped VST3 did not grow clap-wrapper's per-channel MIDI parameter bank. Turning on the MIDI dialect would add those parameters, and they are not marked hidden.
* Good, because one CLAP implementation is the whole plugin, which is what the wrapper is for.
* Bad, because we would write and keep parameters, persistence, smoothing, polyphonic modulation, note expressions and the iced/baseview parenting that nice-plug already has. The spike's CLAP is about 600 lines for a sine and an empty X11 window.
* Bad, because clack has been quiet since 0.2.0, and the API is still allowed to break.
* Neutral, because the 573 KiB CLAP is the smallest binary. The wrapper adds a 930 KiB VST3 that `dlopen`s it.

### truce for every format

truce 7.0.2 was published 2026-11-30 (7.0.0 landed 2026-11-27). The repository was created 2026-03-22 and is already at major version 7. At least 100 commits since 2026-09-01. MSRV 1.95. It passed the same Linux audio, state, `clap-validator` and `pluginval` checks. AU v2 and v3 are in `truce-au`, behind `#[cfg(target_os = "macos")]` and `#[cfg(target_os = "ios")]`.

* Good, because CLAP, VST3, standalone and AU come from one Rust codebase, and the Linux checks passed.
* Good, because VST3 MIDI uses hidden proxy parameters (`kIsHidden`, ids from `1 << 25`, 130 controllers by 16 channels) instead of putting them in the plugin's parameter list. Note expressions map to per-note MIDI 2 events. That fits the host-slot pool better than nice-plug's `MidiCCs` bank.
* Good, because `truce-iced` and `truce-gui` exist. The spike's empty grid is the built-in editor, and pluginval opened it.
* Bad, because the licence is `LicenseRef-TruceLicense-1.0`: MIT or Apache-2.0, plus a rider that needs written permission to resell truce as a commercial framework or framework service. Section 2.2 says an audio plug-in is not that offering, so shipping Lethalis is allowed. The rider is still an extra restriction on the same source, it is not an OSI id, and it is not in the allow-list. `cargo deny` rejects it until someone adds an exception. GPL-3 section 7 does not allow further restrictions; whether this rider is one of them is a legal reading, and it is not required, because the other two options are plain ISC and MIT.
* Bad, because display names are `&'static str` and the CLAP wrapper only sends `CLAP_PARAM_RESCAN_VALUES`. There is no public "rename this parameter and tell the host" call. The same hole as nice-plug, without a `String` already sitting behind the name.
* Bad, because the default automation chunk is 32 samples. Sample accuracy means setting `min_subblock_samples` to 1, which the spike did. Leaving the default would coalesce a move inside those 32 samples.
* Bad, because the pace is the risk the plan named. v7 is three days old as of this ADR, the MSRV jumped to 1.95, and the empty-editor binary is 11 MiB because the GUI crate still linked wgpu. The windowing crate is `baseview-truce` 0.2.1, not the baseview 0.4 that nice-plug and iced_baseview use.
* Neutral, because VST2 is optional and their notes say the shim is clean-room. We still do not enable it. The project does not ship VST2.

## More Information

* Spike branch: `spike/plugin-framework`, commit `da8c46eb`. It is not merged. Its plugin ids are not the product ids; those stay in ADR-0003.
* Issue: `#2`.
* Revisit the nice-plug patch for live titles when the host-slot pool is built (ADR-0008). Revisit the whole choice only if nice-plug stops taking the patch and the `HostBridge` port to clack is cheaper than maintaining it. truce comes back only if its licence is accepted onto the allow-list and the rename hole is closed.
