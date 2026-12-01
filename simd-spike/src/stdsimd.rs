// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Nightly `std::simd` reference for the same kernel.
//!
//! Not a candidate. `std::simd` is still `feature(portable_simd)` on stable
//! 1.100.1 and nightly 1.102.0 (2026-11-30). Tracking issue: rust-lang/rust#86656.

use std::simd::prelude::*;
use std::simd::{f32x16, f32x4, f32x8, i32x16, i32x4, i32x8};

use crate::kernel::{
    Block, Chunk, FRAME_MAX, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23,
    TWO_15, gather_lanes,
};

macro_rules! std_kernel {
    ($entry:ident, $voice:ident, $f:ident, $i:ident, $n:literal) => {
        #[inline(always)]
        fn $entry(block: &mut Block<'_>) {
            let voices = block.phase.len();
            let n_samples = block.n_samples;
            let mut base = 0;
            while base + $n <= voices {
                let mut chunk = Chunk::load(block, base, $n);
                let mut phase = $f::from_array(take::<$n>(&chunk.phase));
                let inc = $f::from_array(take::<$n>(&chunk.inc));
                let frame = $f::from_array(take::<$n>(&chunk.frame));
                let cutoff = $f::from_array(take::<$n>(&chunk.cutoff));
                let resonance = $f::from_array(take::<$n>(&chunk.resonance));
                let mut ic1 = $f::from_array(take::<$n>(&chunk.ic1));
                let mut ic2 = $f::from_array(take::<$n>(&chunk.ic2));
                for sample in 0..n_samples {
                    let (next_phase, next_ic1, next_ic2, low) =
                        $voice(phase, inc, frame, cutoff, resonance, ic1, ic2, block.table);
                    phase = next_phase;
                    ic1 = next_ic1;
                    ic2 = next_ic2;
                    let lanes = low.to_array();
                    let out_at = sample * voices + base;
                    block.out[out_at..out_at + $n].copy_from_slice(&lanes);
                }
                chunk.phase[..$n].copy_from_slice(&phase.to_array());
                chunk.ic1[..$n].copy_from_slice(&ic1.to_array());
                chunk.ic2[..$n].copy_from_slice(&ic2.to_array());
                chunk.store_state(block, base);
                base += $n;
            }
        }

        #[inline(always)]
        fn $voice(
            mut phase: $f,
            inc: $f,
            frame: $f,
            cutoff: $f,
            resonance: $f,
            ic1: $f,
            ic2: $f,
            table: &[f32],
        ) -> ($f, $f, $f, $f) {
            let half = $f::splat(0.5);
            let one = $f::splat(1.0);
            let two = $f::splat(2.0);
            let two_half = $f::splat(2.5);
            let one_half = $f::splat(1.5);
            let pi = $f::splat(PI);
            let third = $f::splat(THIRD);
            let two_15 = $f::splat(TWO_15);
            let seventeen = $f::splat(SEVENTEEN_315);
            let table_len = $f::splat(TABLE_LEN as f32);
            let two23 = $f::splat(TWO23);
            let frame_max = $f::splat(FRAME_MAX);
            let zero = $f::splat(0.0);
            let mask = $i::splat(TABLE_MASK);
            let one_i = $i::splat(1);
            let two_i = $i::splat(2);
            let last_frame = $i::splat(3);

            let pos = phase * table_len;
            let rounded = (pos + two23) - two23;
            let i = rounded.simd_gt(pos).select(rounded - one, rounded);
            let frac = pos - i;
            let i0 = i.cast::<i32>() & mask;
            let im1 = (i0 - one_i) & mask;
            let i1 = (i0 + one_i) & mask;
            let i2 = (i0 + two_i) & mask;
            let frame = frame.simd_min(frame_max).simd_max(zero);
            let frame_rounded = (frame + two23) - two23;
            let fi = frame_rounded
                .simd_gt(frame)
                .select(frame_rounded - one, frame_rounded);
            let ff = frame - fi;
            let f0 = fi.cast::<i32>();
            let f1 = (f0 + one_i).simd_min(last_frame);
            let f0a = pad::<$n>(f0.to_array());
            let f1a = pad::<$n>(f1.to_array());
            let im1a = pad::<$n>(im1.to_array());
            let i0a = pad::<$n>(i0.to_array());
            let i1a = pad::<$n>(i1.to_array());
            let i2a = pad::<$n>(i2.to_array());
            let g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
                $f::from_array(take::<$n>(&gather_lanes(table, frames, indices, $n, $n)))
            };
            let s0 = hermite4!(
                g(&f0a, &im1a),
                g(&f0a, &i0a),
                g(&f0a, &i1a),
                g(&f0a, &i2a),
                frac,
                half,
                two,
                two_half,
                one_half
            );
            let s1 = hermite4!(
                g(&f1a, &im1a),
                g(&f1a, &i0a),
                g(&f1a, &i1a),
                g(&f1a, &i2a),
                frac,
                half,
                two,
                two_half,
                one_half
            );
            let osc = s0 + (s1 - s0) * ff;
            phase = phase + inc;
            phase = phase.simd_ge(one).select(phase - one, phase);
            let (ic1, ic2, low) = svf_lp!(
                osc, cutoff, resonance, ic1, ic2, one, two, pi, third, two_15, seventeen
            );
            (phase, ic1, ic2, low)
        }
    };
}

fn take<const N: usize>(values: &[f32]) -> [f32; N] {
    let mut array = [0.0; N];
    array.copy_from_slice(&values[..N]);
    array
}

fn pad<const N: usize>(values: [i32; N]) -> [i32; MAX_LANES] {
    let mut out = [0; MAX_LANES];
    out[..N].copy_from_slice(&values);
    out
}

std_kernel!(kernel_x4, voice_x4, f32x4, i32x4, 4);
std_kernel!(kernel_x8, voice_x8, f32x8, i32x8, 8);
std_kernel!(kernel_x16, voice_x16, f32x16, i32x16, 16);

#[inline(never)]
pub fn process_x4(block: &mut Block<'_>) {
    kernel_x4(block);
}
#[inline(never)]
pub fn process_x8(block: &mut Block<'_>) {
    kernel_x8(block);
}
#[inline(never)]
pub fn process_x16(block: &mut Block<'_>) {
    kernel_x16(block);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx2,fma")]
#[inline(never)]
pub unsafe fn process_x8_avx2(block: &mut Block<'_>) {
    kernel_x8(block);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx512f,avx512dq,avx512bw,avx512vl,fma")]
#[inline(never)]
pub unsafe fn process_x16_avx512(block: &mut Block<'_>) {
    kernel_x16(block);
}
