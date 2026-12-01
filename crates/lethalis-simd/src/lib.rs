// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Wide `f32` arithmetic for Lethalis.
//!
//! This crate is the only place that names a SIMD implementation. Callers
//! see one facade, which will cover x86 (SSE and AVX) and NEON, including
//! the Windows `arm64ec` ABI. Nothing in here performs I/O.
//!
//! `unsafe` is allowed in this crate and nowhere else in the workspace
//! except `lethalis-plugin`. Every `unsafe` block needs a `// SAFETY:`
//! comment that states the invariant, enforced by Clippy.
//!
//! # Real-time safety
//!
//! Everything this crate exports is called from the audio thread. It must
//! not allocate, lock, or make a system call.

#![no_std]

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_simd::NAME, "lethalis-simd");
/// ```
pub const NAME: &str = "lethalis-simd";
