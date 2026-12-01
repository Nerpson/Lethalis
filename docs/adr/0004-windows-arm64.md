---
status: proposed
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Ship separate native ARM64 and ARM64EC binaries, and leave Arm64X for the mirror

## Context and Problem Statement

A Windows on ARM PC runs three kinds of host, and a DLL built for one kind does not load in the others:

* Native ARM64 hosts load a native ARM64 DLL or an Arm64X DLL. Bitwig Studio 5.3 and later is in this group and can also sandbox an Arm64EC or x64 plugin. Studio One and Cakewalk (Fender Studio) are native and do not sandbox a foreign plugin in-process.
* Arm64EC hosts load an Arm64EC DLL, an x64 DLL under emulation, or an Arm64X DLL. They do not load a native ARM64 DLL. Cubase and Nuendo 14.0.20 and later, and REAPER, are in this group.
* x64 hosts under emulation load an x64 DLL or an Arm64X DLL. Ableton Live and FL Studio are in this group. Native builds of both have been announced and are not what an ARM PC runs today.

Arm64X is one PE that contains a native ARM64 image and an Arm64EC image. Microsoft recommends it for plugins because one file then loads in all three kinds of host. CLAP has no architecture folders: `Common Files\CLAP\Lethalis.clap` is one path, so Arm64X is the only way for that single file to be native in every host on one ARM PC. VST3 does have folders. Steinberg's Windows bundle layout is `Contents\x86_64-win`, `Contents\arm64-win`, `Contents\arm64ec-win` and `Contents\arm64x-win`.

Issue `#3` asks which of those images Lethalis ships for CLAP, for the VST3 bundle clap-wrapper produces, and for the standalone, and whether the `fearless_simd` `arm64ec` cfg fix from [ADR-0007](0007-simd.md) is part of that package. The GitHub mirror from [ADR-0009](0009-ci-topology.md) is not live, so nothing here has been loaded on Windows.

## Decision Drivers

* A native ARM64 host that does not sandbox (Studio One, Cakewalk) must get a native ARM64 plugin. An x64-only or Arm64EC-only CLAP does not load there.
* Cubase, Nuendo and REAPER must get an Arm64EC plugin if they are to run native. An x64 VST3 under emulation is the fallback, and it gives up the point of a Windows ARM64 build for those hosts.
* Ableton and FL on an ARM PC must still get an x64 plugin.
* CLAP's one-file install path cannot hold two architectures of `Lethalis.clap`.
* The package has to be buildable on the pinned toolchain, Rust 1.100.1. Arm64X in particular has to load in an x64 process, which is the failure in [rust-lang/rust#145154](https://github.com/rust-lang/rust/issues/145154).
* `fearless_simd` 1.3.0 must actually emit NEON for every ARM image we ship. ADR-0007 already records that it does not, on `arm64ec`.

## Considered Options

* One Arm64X image for CLAP, VST3 and the standalone, plus the existing x64 build for x64 PCs.
* Separate images: native ARM64 and ARM64EC for the plugins, native ARM64 for the standalone, and x64 everywhere an x64 host needs it.
* Native ARM64 only, and let Arm64EC hosts and emulated x64 hosts load the x64 plugin.

## Decision Outcome

Chosen option: "Separate images", because each host kind then has a DLL it can load, and Arm64X is not yet something this toolchain has linked or loaded. The choice stays **proposed** until the `windows-11-arm` job has built both ABIs and load-checked them. That job cannot run while the GitHub mirror is dark.

What ships:

* **VST3.** One bundle, three Windows folders. `x86_64-win` for x64 hosts, including Live and FL under emulation. `arm64-win` for native ARM64 hosts. `arm64ec-win` for Cubase, Nuendo and REAPER. `arm64x-win` is not in this package.
* **CLAP.** One file per install. An x64 Windows install gets the x64 `.clap`. An ARM Windows install gets the native ARM64 `.clap` (`aarch64-pc-windows-msvc`, PE machine `0xAA64`). Cubase, REAPER, Live and FL on that same ARM PC cannot load that CLAP in-process. They use the VST3, which has a matching folder. An Arm64X `.clap` would be the one file that is native in all three host kinds. It waits on the mirror.
* **Standalone.** The process is ours, so it is native ARM64 on an ARM PC and x64 on an x64 PC. There is no Arm64EC standalone.

clap-wrapper 0.18.0 does not do this layout on its own. The top-level build calls `target_add_vst3_wrapper` without `WINDOWS_FOLDER_VST3`, and the default is a single-file `.vst3` (confirmed at configure time: "Building VST3 Single File"). A single file cannot hold three architectures. The packaging build passes `WINDOWS_FOLDER_VST3 TRUE`. The folder name comes from `CMAKE_SYSTEM_PROCESSOR` in `cmake/wrap_vst3.cmake`: `AMD64` becomes `x86_64-win`, `ARM64` becomes `arm64-win`, and any other value is used raw. `ARM64EC` would therefore land in `ARM64EC-win`. The packaging step normalizes that directory to `arm64ec-win`. There is no `arm64x` case.

### The fearless_simd cfg fix

It is required. The `arm64ec-win` VST3 is an `arm64ec` image, and ADR-0007's NEON backend is compiled only for `target_arch = "aarch64"`. On `arm64ec-pc-windows-msvc`, rustc 1.100.1 reports `target_arch="arm64ec"` and `target_feature="neon"`. `core::arch::arm64ec` does not exist. `core::arch::aarch64` does: a four-wide add compiled with `rustc 1.100.1` (`--emit asm`, opt-level 3) contains `fadd v0.4s, v0.4s, v1.4s`. `fearless_simd` 1.3.0 never reaches that path. Every NEON cfg in that crate is `target_arch = "aarch64"` (the module gate is `src/lib.rs` around the `aarch64` module, and the same test is repeated in `generated.rs`, `kernel_macros.rs`, `macros.rs` and `transmute.rs`). An `arm64ec` build typechecks and then uses the scalar fallback.

The native ARM64 CLAP and the standalone are `target_arch = "aarch64"`. They already get the NEON backend. No cfg change for those two.

How to apply it, when `lethalis-simd` takes the dependency and before the `arm64ec-win` image is a product binary:

1. Patch `fearless_simd` so each NEON cfg becomes `any(target_arch = "aarch64", target_arch = "arm64ec")`. Leave `use core::arch::aarch64` as it is.
2. Carry that as a `[patch]` until the same change is upstream. The algorithms stay upstream. This is the patch ADR-0007 already describes.
3. Confirm with `cargo rustc --target arm64ec-pc-windows-msvc --emit asm` that a 4-wide kernel emits `fadd v` / `fmla` and not scalar `fadd s`.
4. The `windows-11-arm` load check below is the load half of that confirmation. The probe DLL in `tools/windows-arm64` already exports a NEON add under that cfg, so the mirror compiles the cfg shape even while `lethalis-simd` is still a stub.

This merge request does not add the dependency or the patch. Nothing in the workspace calls `fearless_simd` yet, and a patch with no caller would not be exercised.

### Consequences

* Good, because every host kind on one ARM PC has a VST3 it can load in-process, and the CLAP that native hosts load is native.
* Good, because a broken Arm64X link cannot take the package down with it. Each image is an ordinary cargo target.
* Bad, because an ARM install has two plugin formats doing different jobs: CLAP for native hosts, VST3 for Arm64EC and emulated x64 hosts. A later Arm64X `.clap` is what removes that split.
* Bad, because the installer carries three VST3 DLLs on ARM instead of one Arm64X DLL. The x64 installer still ships only `x86_64-win`, the x64 `.clap` and the x64 standalone. The ARM installer ships all three VST3 folders, the native `.clap` and the native standalone. `ArchitecturesAllowed=x64compatible or arm64` and `Check: IsArm64` stay the installer shape from the plan.
* Bad, because `fearless_simd` needs a patch before the `arm64ec` image is allowed to call it. Shipping that image on the scalar fallback would be a silent performance bug.

### Confirmation

`tools/ci-windows-arm64.sh`, from the `windows-arm64` job in `.github/workflows/non-linux.yml` and from the `windows-11-arm` leg of `.github/workflows/spike-hosts.yml`:

* `cargo build --locked --workspace --target arm64ec-pc-windows-msvc` on the runner, after `tools/ci-non-linux.sh` has already tested the native ARM64 host toolchain.
* Build `tools/windows-arm64` for `aarch64-pc-windows-msvc` and for `arm64ec-pc-windows-msvc`. The cdylib exports `lethalis_probe_add4`, compiled with `core::arch::aarch64` under `any(target_arch = "aarch64", target_arch = "arm64ec")`.
* A native ARM64 process `LoadLibraryW`s the native DLL and refuses the Arm64EC DLL. An Arm64EC process does the opposite. The loader also checks the COFF machine: `0xAA64` for the native DLL, `0xA641` (`IMAGE_FILE_MACHINE_ARM64EC`) for the Arm64EC DLL.

Off Windows the script exits 0 without building. GitLab's Linux job does not run it. This ADR is accepted only after that job has gone green on the mirror. An Arm64X experiment is not part of the job. Adding `/machine:arm64x` and an x64-host load of the result is a follow-up that can replace the two ARM VST3 folders and the native-only CLAP. It does not land in the same change as the first green load check.

What was checked from Linux on 2026-12-01, and what was not:

* `cargo-xwin` 0.24.2 with rustc 1.100.1 (LLVM 23.1.5) linked a clack 0.2.0 cdylib, no GUI, for `aarch64-pc-windows-msvc`. `lethalis_arm64_shell.dll` is 153088 bytes, COFF machine `0xAA64`.
* The same crate compiled for `arm64ec-pc-windows-msvc`. rustc invoked `lld-link /machine:arm64ec` and then failed: `xwin` 0.10.0 only splats x86, x64, arm and arm64 import libraries, and `kernel32.lib` / `softintrin.lib` were absent from `lib/arm64ec`. The Visual Studio 17.14 catalog has no non-spectre `Microsoft.VC.*.CRT.ARM64EC.Desktop` package. The ARM64 desktop CRT vsix (14.44.35207) contains `lib/arm64` only. Linking Arm64EC from this Linux sysroot is not available. The GitHub runner's MSVC install is where that link happens.
* `cargo check --locked --workspace --all-targets --target arm64ec-pc-windows-msvc` passes on the pinned toolchain. That is a typecheck, not a link.
* clap-wrapper 0.18.0's VST3, pointed at the CLAP SDK 1.2.10 and the VST3 SDK 3.8.0 already on disk, cross-compiled with clang-cl 18.1.3. The splatted MSVC STL (Clang 19 or newer) needed `-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH`. The cargo-xwin CMake toolchain clears the standard libraries, so the final link needed `user32.lib`, `ole32.lib` and `shell32.lib`. `LethalisArm64Shell.vst3` is 941568 bytes, machine `0xAA64`. The standalone configure stopped because `guarantee_wil` had no WIL SDK. `CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES` fetches that on the runner.
* No DLL was loaded. Wine is not a stand-in for the two ARM ABIs, and this VM is x64 Linux.

Rust 1.100.1 contains the Windows TLS change from [rust-lang/rust#148799](https://github.com/rust-lang/rust/pull/148799). The 1.98.0 release notes call it "Switch the destructors implementation for thread locals on Windows to use Fiber Local Storage (FLS)", and that is the fix named on issue 145154 for an x64 process crashing inside an Arm64X DLL. Containing the fix is not the same as having loaded one. The mirror still has to do that before Arm64X is a candidate.

## Pros and Cons of the Options

### One Arm64X image

* Good, because one `.clap` and one VST3 DLL would load in native ARM64 hosts, Arm64EC hosts and x64 hosts. That is the layout Microsoft documents for plugins, and it is the only single-file CLAP that is native everywhere on one ARM PC.
* Good, because the installer copies one ARM plugin instead of two.
* Bad, because producing it means linking an `aarch64-pc-windows-msvc` staticlib and an `arm64ec-pc-windows-msvc` staticlib with `link.exe /machine:arm64x`. cargo-xwin 0.24.2 has no `arm64ec` sysroot, and this VM has no `link.exe`. The link has not been attempted.
* Bad, because rustc 1.100.1 has the FLS fix and has never loaded an Arm64X DLL in an x64 process in this project. Issue 145154 is the failure mode if the fix is incomplete for a cdylib.
* Bad, because clap-wrapper 0.18.0 has no `arm64x-win` mapping. We would be inventing the folder on top of an unproven link.
* Bad, because one bad image breaks every host kind at once.

### Separate native ARM64 and ARM64EC images

* Good, because the VST3 bundle covers all three host kinds with ordinary cargo targets, and the native CLAP covers the hosts that are actually native ARM64.
* Good, because the `arm64ec` half is exactly the image ADR-0007's cfg patch is for, so the patch has a concrete caller.
* Good, because a failure is per image. The native CLAP can ship even if the Arm64EC link is still red.
* Bad, because CLAP on an ARM install is invisible to Cubase, REAPER, Live and FL. Those hosts use VST3 until an Arm64X `.clap` exists.
* Bad, because the Arm64EC import libraries are not in the xwin 0.10.0 splat, so the Linux cross-link of that one image is unproven. The runner has to be the first successful link.
* Bad, because clap-wrapper's top-level build emits a single-file VST3, and its processor case does not know `arm64ec`. Both are small, and both are ours to pass in.

### Native ARM64 only

* Good, because there is no `arm64ec` cfg patch, no second link, and the Linux cross-compile of the CLAP already produced a `0xAA64` DLL.
* Good, because Bitwig can sandbox an x64 plugin, so Bitwig users would still have a fallback.
* Bad, because Studio One and Cakewalk cannot load an x64 or Arm64EC plugin in-process, and Cubase, Nuendo and REAPER cannot load the native ARM64 DLL at all. They would run the x64 VST3 under emulation. That is a Windows ARM64 build that is native only for some hosts.
* Bad, because it throws away the `arm64ec-pc-windows-msvc` target that ADR-0007 called out, and the NEON cfg fix with it.

## More Information

* Issue `#3`. Depends on [ADR-0002](0002-plugin-framework.md) for clack and clap-wrapper, on [ADR-0007](0007-simd.md) for the cfg patch, and on [ADR-0009](0009-ci-topology.md) for the runner. ADR-0002 is still proposed and is a different merge request. This one does not touch it.
* Revisit Arm64X when `tools/ci-windows-arm64.sh` is green and a follow-up has linked `/machine:arm64x` and loaded that DLL from an x64 process on `windows-11-arm`. If that load works, the ARM CLAP becomes the Arm64X file and the two ARM VST3 folders can collapse into `arm64x-win`. The x64 folder stays, for x64 PCs.
* The host split above is the one the packaging plan was written against (Bitwig 5.3 sandboxing, Cubase and Nuendo 14.0.20, REAPER on Arm64EC, Live and FL still x64). A host that ships a native build later changes which folder it picks. It does not by itself remove a folder.
