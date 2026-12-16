// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Flush denormal floats for one audio callback.
//!
//! On `x86_64` the scope sets flush-to-zero and denormals-are-zero in MXCSR
//! and restores the previous value when it drops. On every other target the
//! same scope is a no-op that still returns and drops. The engine crate
//! denies `unsafe` everywhere else; MXCSR is the one register write.

#![allow(unsafe_code)]

/// FTZ, MXCSR bit 15.
#[cfg(target_arch = "x86_64")]
const FLUSH_TO_ZERO: u32 = 1 << 15;

/// DAZ, MXCSR bit 6.
#[cfg(target_arch = "x86_64")]
const DENORMALS_ARE_ZERO: u32 = 1 << 6;

/// MXCSR flags set for the audio callback, restored on drop.
///
/// # Real-time safety
///
/// Does not allocate or lock. On `x86_64` it reads and writes MXCSR.
#[must_use = "the scope restores MXCSR when dropped"]
pub(crate) struct DenormalScope {
    #[cfg(target_arch = "x86_64")]
    previous: u32,
}

impl DenormalScope {
    /// Set flush-to-zero and denormals-are-zero for this thread.
    ///
    /// On `x86_64` the previous MXCSR is saved. On other targets the scope
    /// still returns; there is no register to change.
    ///
    /// # Real-time safety
    ///
    /// Does not allocate or lock.
    pub(crate) fn enter() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            let previous = mxcsr();
            // SAFETY: `_mm_setcsr` writes this thread's MXCSR. The value is
            // the previous register with FTZ and DAZ set. No other thread's
            // floating-point state is touched; MXCSR is per thread.
            set_mxcsr(previous | FLUSH_TO_ZERO | DENORMALS_ARE_ZERO);
            Self { previous }
        }
        // No fields on this target: the struct is still a brace struct, so
        // `Self` without braces does not construct it. macOS and Windows
        // ARM64 are this target.
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Drop for DenormalScope {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        {
            // SAFETY: restores the MXCSR value saved by `enter` on this thread.
            set_mxcsr(self.previous);
        }
    }
}

#[cfg(target_arch = "x86_64")]
pub(crate) fn mxcsr() -> u32 {
    let mut value = 0_u32;
    // SAFETY: `stmxcsr` writes this thread's MXCSR into `value`. It does not
    // change the register. MXCSR is per thread.
    unsafe {
        std::arch::asm!(
            "stmxcsr [{value}]",
            value = in(reg) &raw mut value,
            options(nostack, preserves_flags)
        );
    }
    value
}

#[cfg(target_arch = "x86_64")]
pub(crate) fn set_mxcsr(value: u32) {
    // SAFETY: `ldmxcsr` loads this thread's MXCSR from `value`. The bits are
    // a previously saved MXCSR, or that value with FTZ and DAZ set.
    unsafe {
        std::arch::asm!(
            "ldmxcsr [{value}]",
            value = in(reg) &raw const value,
            options(nostack, preserves_flags, readonly)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::DenormalScope;

    #[test]
    fn denormal_helpers_return() {
        let scope = DenormalScope::enter();
        drop(scope);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn x86_64_sets_ftz_and_daz_then_restores_mxcsr() {
        use super::{DENORMALS_ARE_ZERO, FLUSH_TO_ZERO, mxcsr, set_mxcsr};

        let original = mxcsr();
        let cleared = original & !(FLUSH_TO_ZERO | DENORMALS_ARE_ZERO);
        set_mxcsr(cleared);
        let scope = DenormalScope::enter();
        let during = mxcsr();
        drop(scope);
        let restored = mxcsr();
        set_mxcsr(original);
        assert_eq!(
            during & (FLUSH_TO_ZERO | DENORMALS_ARE_ZERO),
            FLUSH_TO_ZERO | DENORMALS_ARE_ZERO
        );
        assert_eq!(restored, cleared);
    }
}
