// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Throwaway comparison of stable SIMD crates for Lethalis ADR-0007.
//! This crate lives only on `spike/simd` and is never merged.

#![cfg_attr(feature = "nightly-simd", feature(portable_simd))]
#![allow(clippy::too_many_arguments, clippy::similar_names)]

#[macro_use]
mod math;

pub mod fearless;
pub mod kernel;
pub mod macerator_k;
pub mod pulp_k;
#[cfg(not(target_arch = "arm64ec"))]
pub mod simdeez_k;
pub mod wide_k;

#[cfg(feature = "nightly-simd")]
pub mod stdsimd;
