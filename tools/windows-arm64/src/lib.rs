// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! DLL the Windows ARM64 job loads.
//!
//! Built twice: `aarch64-pc-windows-msvc` and `arm64ec-pc-windows-msvc`.
//! The export is the cfg shape ADR-0004 requires of `fearless_simd`: NEON
//! intrinsics from `core::arch::aarch64` on both `aarch64` and `arm64ec`.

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
