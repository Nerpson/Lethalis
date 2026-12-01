// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Native ARM64 DLL the `windows-11-arm` job loads.
//!
//! ADR-0004 ships `aarch64-pc-windows-msvc`. On that target
//! `fearless_simd` 1.3.0 already compiles NEON. The intrinsic below also
//! compiles for `arm64ec`; that crate does not, so this job does not build
//! an ARM64EC image.

/// Add the first lanes of two `f32x4` values with NEON.
///
/// # Safety
///
/// `a` and `b` must each point at four readable `f32`s.
#[cfg(any(target_arch = "aarch64", target_arch = "arm64ec"))]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn lethalis_probe_add4(a: *const f32, b: *const f32) -> f32 {
    // SAFETY: the caller guarantees four readable floats at each pointer.
    unsafe {
        let x = core::arch::aarch64::vld1q_f32(a);
        let y = core::arch::aarch64::vld1q_f32(b);
        let z = core::arch::aarch64::vaddq_f32(x, y);
        let mut out = [0f32; 4];
        core::arch::aarch64::vst1q_f32(out.as_mut_ptr(), z);
        out[0]
    }
}
