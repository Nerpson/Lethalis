// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Sample-level DSP primitives for Lethalis.
//!
//! Oscillators, filters, envelopes and oversampling glue live here. The
//! crate is `no_std` and has no I/O and no threads. It depends only on the
//! SIMD facade.
//!
//! # Real-time safety
//!
//! Processors in this crate run on the audio thread. They must not
//! allocate, lock, or make a system call. Any later exception has to be
//! written on the function, in a `# Real-time safety` section.

#![no_std]

/// Workspace package name.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_dsp::NAME, "lethalis-dsp");
/// ```
pub const NAME: &str = "lethalis-dsp";

/// Workspace crates this crate links against, in architecture order.
///
/// The order is the one in the workspace documentation. The dependency
/// check compares sets, so reordering the list does not hide an edge.
///
/// # Examples
///
/// ```
/// assert_eq!(lethalis_dsp::DEPENDENCIES, ["lethalis-simd"]);
/// ```
pub const DEPENDENCIES: &[&str] = &[lethalis_simd::NAME];
