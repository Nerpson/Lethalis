---
status: proposed
date: 2026-12-01
decision-makers: Nicolas Jullien
---

# Ship native ARM64 and x64, and leave ARM64EC until fearless_simd supports it

## Context and Problem Statement

A Windows on ARM PC runs three kinds of host, and a DLL built for one kind does not load in the others:

* Native ARM64 hosts load a native ARM64 DLL or an Arm64X DLL. Bitwig Studio 5.3 and later is in this group and can also sandbox an Arm64EC or x64 plugin. Studio One and Cakewalk (Fender Studio) are native and do not sandbox a foreign plugin in-process.
* Arm64EC hosts load an Arm64EC DLL, an x64 DLL under emulation, or an Arm64X DLL. They do not load a native ARM64 DLL. Cubase and Nuendo 14.0.20 and later, and REAPER, are in this group.
* x64 hosts under emulation load an x64 DLL or an Arm64X DLL. Ableton Live and FL Studio are in this group. Native builds of both have been announced and are not what an ARM PC runs today.

Arm64X is one PE that contains a native ARM64 image and an Arm64EC image. Microsoft recommends it for plugins because one file then loads in all three kinds of host. CLAP has no architecture folders: `Common Files\CLAP\Lethalis.clap` is one path, so Arm64X is the only way for that single file to be native in every host on one ARM PC. VST3 does have folders. Steinberg's Windows bundle layout is `Contents\x86_64-win`, `Contents\arm64-win`, `Contents\arm64ec-win` and `Contents\arm64x-win`.

Issue `#3` asks which of those images Lethalis ships for CLAP, for the VST3 bundle clap-wrapper produces, and for the standalone, and whether the `fearless_simd` `arm64ec` cfg fix from [ADR-0007](0007-simd.md) is part of that package. The GitHub mirror from [ADR-0009](0009-ci-topology.md) is not live, so nothing here has been loaded on Windows.

## Decision Drivers

* A native ARM64 host that does not sandbox (Studio One, Cakewalk) must get a native ARM64 plugin. An x64-only CLAP does not load there.
* Dependencies stay as published. A `[patch]`, or a git pin, of `fearless_simd` is not how this package gets NEON. The same preference is why the host-facing parameter names stay ASCII, and why the native CLAP is clack rather than a patched nice-plug.
* An ARM image that calls `fearless_simd` has to actually run NEON. ADR-0007's reason for that crate is the vector backend. A scalar fallback that typechecks is the failure the crate's own authors treat as silent.
* Ableton and FL on an ARM PC must still get an x64 plugin. Cubase, Nuendo and REAPER can load that same x64 VST3 under emulation. They do not get a native Arm64EC image until it can be NEON without a patch.
* CLAP's one-file install path cannot hold two architectures of `Lethalis.clap`.
* The package has to be buildable on the pinned toolchain, Rust 1.100.1. Arm64X in particular has to load in an x64 process, which is the failure in [rust-lang/rust#145154](https://github.com/rust-lang/rust/issues/145154).

## Considered Options

* One Arm64X image for CLAP, VST3 and the standalone, plus the existing x64 build for x64 PCs.
* Separate images: native ARM64 and ARM64EC for the plugins, native ARM64 for the standalone, and x64 everywhere an x64 host needs it. NEON on the ARM64EC half comes from a `[patch]` of `fearless_simd`, or from shipping 1.3.0's scalar fallback until upstream releases the cfg.
* Native ARM64 and x64 only. ARM64EC hosts load the x64 VST3 under emulation. No `arm64ec-win` until a crates.io release of `fearless_simd` compiles NEON for `target_arch = "arm64ec"`.

## Decision Outcome

Chosen option: "Native ARM64 and x64 only", because `fearless_simd` 1.3.0 is the current crates.io release (published 2026-11-24) and it does not compile its NEON backend for `arm64ec`. The default branch has no `arm64ec` mention either (GitHub code search on `linebender/fearless_simd`, 2026-12-01). Carrying a `[patch]` would get NEON now and would also be the dependency habit this project keeps refusing. Shipping the ARM64EC image on the scalar fallback would be a DSP build that looks finished and is not. The x64 VST3 already has the SSE and AVX backends, and an Arm64EC host is allowed to load it.

The choice stays **proposed** until the `windows-11-arm` job has load-checked the native ARM64 DLL. That job cannot run while the GitHub mirror is dark.

What ships:

* **VST3.** `x86_64-win` and `arm64-win`. No `arm64ec-win` and no `arm64x-win`. Cubase, Nuendo and REAPER on an ARM PC load `x86_64-win` under emulation. Native hosts load `arm64-win`. Live and FL load `x86_64-win` as well.
* **CLAP.** One file per install. An x64 Windows install gets the x64 `.clap`. An ARM Windows install gets the native ARM64 `.clap` (`aarch64-pc-windows-msvc`, PE machine `0xAA64`). That image is `target_arch = "aarch64"`, so `fearless_simd` 1.3.0 already compiles NEON for it. Cubase, REAPER, Live and FL on that same ARM PC cannot load that CLAP in-process. They use the VST3.
* **Standalone.** Native ARM64 on an ARM PC and x64 on an x64 PC. The process is ours, so it is not Arm64EC.

clap-wrapper 0.18.0's top-level build calls `target_add_vst3_wrapper` without `WINDOWS_FOLDER_VST3`, and the default is a single-file `.vst3` (confirmed at configure time: "Building VST3 Single File"). A single file cannot hold both `x86_64-win` and `arm64-win`. The packaging build passes `WINDOWS_FOLDER_VST3 TRUE`. `CMAKE_SYSTEM_PROCESSOR` of `AMD64` and `ARM64` already map to those two folder names in `cmake/wrap_vst3.cmake`. No rename step is required for this package.

### fearless_simd stays unpatched

The cfg fix is real, and it is not part of this package.

On `arm64ec-pc-windows-msvc`, rustc 1.100.1 reports `target_arch="arm64ec"` and `target_feature="neon"`. `core::arch::arm64ec` does not exist. `core::arch::aarch64` does: a four-wide add compiled with `rustc 1.100.1` (`--emit asm`, opt-level 3) contains `fadd v0.4s, v0.4s, v1.4s`. `fearless_simd` 1.3.0 never reaches that path. Every NEON cfg in that crate is `target_arch = "aarch64"` (the module gate is `src/lib.rs` around the `aarch64` module, and the same test is repeated in `generated.rs`, `kernel_macros.rs`, `macros.rs` and `transmute.rs`). An `arm64ec` build typechecks and then uses the scalar fallback.

The native ARM64 CLAP, the `arm64-win` VST3 and the standalone do not hit that gap.

Sending the one-line cfg upstream (`any(target_arch = "aarch64", target_arch = "arm64ec")`, `use core::arch::aarch64` unchanged) is fine. Adopting it means bumping to the crates.io release that contains it. `deny.toml` allows no git source, so a git revision is not a stand-in for that release, and a `[patch]` is not either. When that release exists, `arm64ec-win` can come back, and the mirror has to load it before it ships. Until then the ARM64EC hosts use `x86_64-win`.

**Nicolas can override the host half of this.** If Cubase, Nuendo and REAPER have to be in-process native before that release, the package grows `arm64ec-win` built with `fearless_simd` 1.3.0 as published, scalar backend and all. That is the override. A carried patch is not.

### Consequences

* Good, because Studio One, Cakewalk and Bitwig get a native ARM64 plugin whose NEON path is the one `fearless_simd` 1.3.0 already compiles, with no patch.
* Good, because the x64 VST3, which every Arm64EC host can load, is the same binary the x64 installer ships, SIMD dispatch included.
* Good, because the Windows ARM CI job is one ABI. It does not wait on the ARM64EC import libraries that `xwin` 0.10.0 does not splat.
* Bad, because Cubase, Nuendo and REAPER on an ARM PC run the plugin under emulation. A later `fearless_simd` release is what makes `arm64ec-win` worth adding.
* Bad, because CLAP on an ARM install is invisible to those hosts, and to Live and FL. They use VST3. An Arm64X `.clap` would close that gap and is still blocked on a load we have not done, and on the same unpatched-NEON problem for its Arm64EC half.
* Bad, because an ARM install carries two VST3 DLLs (`x86_64-win` and `arm64-win`) so the emulated hosts and the native hosts each find a match. The x64 installer ships only `x86_64-win`, the x64 `.clap` and the x64 standalone.

### Confirmation

`tools/ci-windows-arm64.sh`, from the `windows-arm64` job in `.github/workflows/non-linux.yml` and from the `windows-11-arm` leg of `.github/workflows/spike-hosts.yml`:

* Build `tools/windows-arm64` for `aarch64-pc-windows-msvc` and `LoadLibraryW` it from the native ARM64 process. The loader checks COFF machine `0xAA64`.
* The script does not build `arm64ec-pc-windows-msvc`. That target comes back with `arm64ec-win`.

Off Windows the script exits 0 without building. GitLab's Linux job does not run it. This ADR is accepted only after that job has gone green on the mirror. An Arm64X link is not part of the job.

What was checked from Linux on 2026-12-01, and what was not:

* `cargo-xwin` 0.24.2 with rustc 1.100.1 (LLVM 23.1.5) linked a clack 0.2.0 cdylib, no GUI, for `aarch64-pc-windows-msvc`. `lethalis_arm64_shell.dll` is 153088 bytes, COFF machine `0xAA64`.
* The same crate compiled for `arm64ec-pc-windows-msvc`. rustc invoked `lld-link /machine:arm64ec` and then failed: `xwin` 0.10.0 only splats x86, x64, arm and arm64 import libraries. That link is no longer on the shipping path.
* `cargo check --locked --workspace --all-targets --target arm64ec-pc-windows-msvc` passes on the pinned toolchain. That is a typecheck of today's crates, which do not yet call `fearless_simd`.
* clap-wrapper 0.18.0's VST3, pointed at the CLAP SDK 1.2.10 and the VST3 SDK 3.8.0 already on disk, cross-compiled with clang-cl 18.1.3. The splatted MSVC STL (Clang 19 or newer) needed `-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH`. The cargo-xwin CMake toolchain clears the standard libraries, so the final link needed `user32.lib`, `ole32.lib` and `shell32.lib`. `LethalisArm64Shell.vst3` is 941568 bytes, machine `0xAA64`. The standalone configure stopped because `guarantee_wil` had no WIL SDK. `CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES` fetches that on the runner.
* No DLL was loaded. Wine is not a stand-in for the ARM ABI, and this VM is x64 Linux.
* `fearless_simd` 1.3.0 was read from the crates.io crate. NEON is gated on `target_arch = "aarch64"` only. No later version is published.

Rust 1.100.1 contains the Windows TLS change from [rust-lang/rust#148799](https://github.com/rust-lang/rust/pull/148799). The 1.98.0 release notes call it "Switch the destructors implementation for thread locals on Windows to use Fiber Local Storage (FLS)", and that is the fix named on issue 145154 for an x64 process crashing inside an Arm64X DLL. Containing the fix is not a reason to ship Arm64X. The Arm64EC half of that DLL would still be scalar with `fearless_simd` 1.3.0, and the x64-host load has not been done.

## Pros and Cons of the Options

### One Arm64X image

* Good, because one `.clap` and one VST3 DLL would load in native ARM64 hosts, Arm64EC hosts and x64 hosts. That is the layout Microsoft documents for plugins, and it is the only single-file CLAP that is native everywhere on one ARM PC.
* Good, because the installer copies one ARM plugin instead of two.
* Bad, because the Arm64EC half is an `arm64ec` image. With `fearless_simd` 1.3.0 that half is scalar unless we patch the crate. Arm64X does not avoid the cfg gap. It hides it inside the file every host loads.
* Bad, because producing it means linking an `aarch64-pc-windows-msvc` staticlib and an `arm64ec-pc-windows-msvc` staticlib with `link.exe /machine:arm64x`. cargo-xwin 0.24.2 has no `arm64ec` sysroot, and this VM has no `link.exe`. The link has not been attempted.
* Bad, because rustc 1.100.1 has the FLS fix and has never loaded an Arm64X DLL in an x64 process in this project. Issue 145154 is the failure mode if the fix is incomplete for a cdylib.
* Bad, because clap-wrapper 0.18.0 has no `arm64x-win` mapping.

### Separate native ARM64 and ARM64EC images

* Good, because the VST3 bundle would cover all three host kinds, and Cubase, Nuendo and REAPER would run in-process.
* Good, because a failure is per image. The native CLAP can ship even if the Arm64EC link is still red.
* Bad, because NEON on the ARM64EC image means a `[patch]` of `fearless_simd` 1.3.0. That is the dependency change this decision is refusing. The published crate's scalar fallback would ship instead, and a voice loop would not be the NEON loop ADR-0007 measured.
* Bad, because the ARM64EC import libraries are not in the xwin 0.10.0 splat, so the Linux cross-link of that image is unproven.
* Bad, because clap-wrapper's top-level build emits a single-file VST3, and its processor case does not know `arm64ec`. Both are small. They are not why this option lost.

### Native ARM64 and x64 only

* Good, because there is no `[patch]`, no git pin, and no scalar ARM64EC image. `fearless_simd` 1.3.0 is used the way it is published, and the native ARM64 image is the target where its NEON backend already builds.
* Good, because the Linux cross-compile of the CLAP already produced a `0xAA64` DLL, and the CI job does not need the ARM64EC sysroot.
* Good, because Arm64EC hosts still get a plugin: the x64 VST3, which they are specified to load, and which has the x86 SIMD backends.
* Bad, because Cubase, Nuendo and REAPER on ARM run that plugin under emulation until a crates.io `fearless_simd` compiles NEON for `arm64ec`.
* Bad, because Studio One and Cakewalk have no sandbox, so they cannot use the x64 CLAP. They are covered by the native ARM64 CLAP and by `arm64-win`, not by the emulated VST3.

## More Information

* Issue `#3`. Depends on [ADR-0002](0002-plugin-framework.md) for clack and clap-wrapper, on [ADR-0007](0007-simd.md) for `fearless_simd`, and on [ADR-0009](0009-ci-topology.md) for the runner. ADR-0002 is still proposed and is a different merge request. This one does not touch it. ADR-0007's follow-up says the cfg patch is required only if this package includes an `arm64ec` image. This decision does not include one, so that patch is not carried. Upstream can still take the cfg. We bump the crate when they release it.
* Revisit `arm64ec-win` and Arm64X when a crates.io `fearless_simd` release gates NEON on `target_arch = "arm64ec"`. Arm64X still needs `/machine:arm64x` and an x64-process load on `windows-11-arm` after that. The x64 folder stays either way, for x64 PCs.
* The host split above is the one the packaging plan was written against (Bitwig 5.3 sandboxing, Cubase and Nuendo 14.0.20, REAPER on Arm64EC, Live and FL still x64). A host that ships a native build later changes which folder it picks. It does not by itself add `arm64ec-win`.
