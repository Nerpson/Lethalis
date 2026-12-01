// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Explicit `fearless_simd` kernel. `#[simd]` recompiles the body for the
//! token's ISA, so passing `Level::as_sse2()` really runs SSE2 on an AVX-512
//! host.

use fearless_simd::prelude::*;
use fearless_simd::{Simd, f32x16, f32x4, f32x8, i32x16, i32x4, i32x8};

use crate::kernel::{
    Block, Chunk, FRAME_MAX, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23,
    TWO_15, gather_lanes,
};
#[fearless_simd_macros::simd]
pub fn kernel_x4<S: Simd>(simd: S, block: &mut Block<'_>) {
    kernel_lanes_4(simd, block);
}

#[fearless_simd_macros::simd]
pub fn kernel_x8<S: Simd>(simd: S, block: &mut Block<'_>) {
    kernel_lanes_8(simd, block);
}

#[fearless_simd_macros::simd]
pub fn kernel_x16<S: Simd>(simd: S, block: &mut Block<'_>) {
    kernel_lanes_16(simd, block);
}

#[inline(always)]
fn kernel_lanes_4<S: Simd>(simd: S, block: &mut Block<'_>) {
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    let mut base = 0;
    while base + 4 <= voices {
        let mut chunk = Chunk::load(block, base, 4);
        let mut phase = f32x4::from_slice(simd, &chunk.phase[..4]);
        let inc = f32x4::from_slice(simd, &chunk.inc[..4]);
        let frame = f32x4::from_slice(simd, &chunk.frame[..4]);
        let cutoff = f32x4::from_slice(simd, &chunk.cutoff[..4]);
        let resonance = f32x4::from_slice(simd, &chunk.resonance[..4]);
        let mut ic1 = f32x4::from_slice(simd, &chunk.ic1[..4]);
        let mut ic2 = f32x4::from_slice(simd, &chunk.ic2[..4]);
        for sample in 0..n_samples {
            let (next_phase, next_ic1, next_ic2, low) =
                voice_x4(simd, phase, inc, frame, cutoff, resonance, ic1, ic2, block.table);
            phase = next_phase;
            ic1 = next_ic1;
            ic2 = next_ic2;
            let lanes: [f32; 4] = low.into();
            let out_at = sample * voices + base;
            block.out[out_at..out_at + 4].copy_from_slice(&lanes);
        }
        let stored: [f32; 4] = phase.into();
        chunk.phase[..4].copy_from_slice(&stored);
        let stored: [f32; 4] = ic1.into();
        chunk.ic1[..4].copy_from_slice(&stored);
        let stored: [f32; 4] = ic2.into();
        chunk.ic2[..4].copy_from_slice(&stored);
        chunk.store_state(block, base);
        base += 4;
    }
}

#[inline(always)]
fn kernel_lanes_8<S: Simd>(simd: S, block: &mut Block<'_>) {
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    let mut base = 0;
    while base + 8 <= voices {
        let mut chunk = Chunk::load(block, base, 8);
        let mut phase = f32x8::from_slice(simd, &chunk.phase[..8]);
        let inc = f32x8::from_slice(simd, &chunk.inc[..8]);
        let frame = f32x8::from_slice(simd, &chunk.frame[..8]);
        let cutoff = f32x8::from_slice(simd, &chunk.cutoff[..8]);
        let resonance = f32x8::from_slice(simd, &chunk.resonance[..8]);
        let mut ic1 = f32x8::from_slice(simd, &chunk.ic1[..8]);
        let mut ic2 = f32x8::from_slice(simd, &chunk.ic2[..8]);
        for sample in 0..n_samples {
            let (next_phase, next_ic1, next_ic2, low) =
                voice_x8(simd, phase, inc, frame, cutoff, resonance, ic1, ic2, block.table);
            phase = next_phase;
            ic1 = next_ic1;
            ic2 = next_ic2;
            let lanes: [f32; 8] = low.into();
            let out_at = sample * voices + base;
            block.out[out_at..out_at + 8].copy_from_slice(&lanes);
        }
        let stored: [f32; 8] = phase.into();
        chunk.phase[..8].copy_from_slice(&stored);
        let stored: [f32; 8] = ic1.into();
        chunk.ic1[..8].copy_from_slice(&stored);
        let stored: [f32; 8] = ic2.into();
        chunk.ic2[..8].copy_from_slice(&stored);
        chunk.store_state(block, base);
        base += 8;
    }
}

#[inline(always)]
fn kernel_lanes_16<S: Simd>(simd: S, block: &mut Block<'_>) {
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    let mut base = 0;
    while base + 16 <= voices {
        let mut chunk = Chunk::load(block, base, 16);
        let mut phase = f32x16::from_slice(simd, &chunk.phase[..16]);
        let inc = f32x16::from_slice(simd, &chunk.inc[..16]);
        let frame = f32x16::from_slice(simd, &chunk.frame[..16]);
        let cutoff = f32x16::from_slice(simd, &chunk.cutoff[..16]);
        let resonance = f32x16::from_slice(simd, &chunk.resonance[..16]);
        let mut ic1 = f32x16::from_slice(simd, &chunk.ic1[..16]);
        let mut ic2 = f32x16::from_slice(simd, &chunk.ic2[..16]);
        for sample in 0..n_samples {
            let (next_phase, next_ic1, next_ic2, low) =
                voice_x16(simd, phase, inc, frame, cutoff, resonance, ic1, ic2, block.table);
            phase = next_phase;
            ic1 = next_ic1;
            ic2 = next_ic2;
            let lanes: [f32; 16] = low.into();
            let out_at = sample * voices + base;
            block.out[out_at..out_at + 16].copy_from_slice(&lanes);
        }
        let stored: [f32; 16] = phase.into();
        chunk.phase[..16].copy_from_slice(&stored);
        let stored: [f32; 16] = ic1.into();
        chunk.ic1[..16].copy_from_slice(&stored);
        let stored: [f32; 16] = ic2.into();
        chunk.ic2[..16].copy_from_slice(&stored);
        chunk.store_state(block, base);
        base += 16;
    }
}

#[inline(always)]
fn trunc_f32x4<S: Simd>(simd: S, x: f32x4<S>) -> f32x4<S> {
    let two23 = f32x4::splat(simd, TWO23);
    let one = f32x4::splat(simd, 1.0);
    let rounded = (x + two23) - two23;
    rounded.simd_gt(x).select(rounded - one, rounded)
}

#[inline(always)]
fn trunc_f32x8<S: Simd>(simd: S, x: f32x8<S>) -> f32x8<S> {
    let two23 = f32x8::splat(simd, TWO23);
    let one = f32x8::splat(simd, 1.0);
    let rounded = (x + two23) - two23;
    rounded.simd_gt(x).select(rounded - one, rounded)
}

#[inline(always)]
fn trunc_f32x16<S: Simd>(simd: S, x: f32x16<S>) -> f32x16<S> {
    let two23 = f32x16::splat(simd, TWO23);
    let one = f32x16::splat(simd, 1.0);
    let rounded = (x + two23) - two23;
    rounded.simd_gt(x).select(rounded - one, rounded)
}

#[inline(always)]
fn indices_from_i32<const N: usize>(values: [i32; N]) -> [i32; MAX_LANES] {
    let mut out = [0; MAX_LANES];
    out[..N].copy_from_slice(&values);
    out
}

#[inline(always)]
fn voice_x4<S: Simd>(
    simd: S,
    mut phase: f32x4<S>,
    inc: f32x4<S>,
    frame: f32x4<S>,
    cutoff: f32x4<S>,
    resonance: f32x4<S>,
    ic1: f32x4<S>,
    ic2: f32x4<S>,
    table: &[f32],
) -> (f32x4<S>, f32x4<S>, f32x4<S>, f32x4<S>) {
    let half = f32x4::splat(simd, 0.5);
    let one = f32x4::splat(simd, 1.0);
    let two = f32x4::splat(simd, 2.0);
    let two_half = f32x4::splat(simd, 2.5);
    let one_half = f32x4::splat(simd, 1.5);
    let pi = f32x4::splat(simd, PI);
    let third = f32x4::splat(simd, THIRD);
    let two_15 = f32x4::splat(simd, TWO_15);
    let seventeen = f32x4::splat(simd, SEVENTEEN_315);
    let table_len = f32x4::splat(simd, TABLE_LEN as f32);
    let mask = i32x4::splat(simd, TABLE_MASK);
    let one_i = i32x4::splat(simd, 1);
    let two_i = i32x4::splat(simd, 2);
    let frame_max = f32x4::splat(simd, FRAME_MAX);
    let zero = f32x4::splat(simd, 0.0);
    let last_frame = i32x4::splat(simd, 3);

    let pos = phase * table_len;
    let i = trunc_f32x4(simd, pos);
    let frac = pos - i;
    let i0 = i.to_int::<i32x4<S>>() & mask;
    let im1 = (i0 - one_i) & mask;
    let i1 = (i0 + one_i) & mask;
    let i2 = (i0 + two_i) & mask;
    let frame = frame.min(frame_max).max(zero);
    let fi = trunc_f32x4(simd, frame);
    let ff = frame - fi;
    let f0 = fi.to_int::<i32x4<S>>();
    let f1 = (f0 + one_i).min(last_frame);
    let f0a = indices_from_i32::<4>(f0.into());
    let f1a = indices_from_i32::<4>(f1.into());
    let im1a = indices_from_i32::<4>(im1.into());
    let i0a = indices_from_i32::<4>(i0.into());
    let i1a = indices_from_i32::<4>(i1.into());
    let i2a = indices_from_i32::<4>(i2.into());
    let g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
        f32x4::from_slice(simd, &gather_lanes(table, frames, indices, 4, 4)[..4])
    };
    let s0 = hermite4!(g(&f0a, &im1a), g(&f0a, &i0a), g(&f0a, &i1a), g(&f0a, &i2a), frac, half, two, two_half, one_half);
    let s1 = hermite4!(g(&f1a, &im1a), g(&f1a, &i0a), g(&f1a, &i1a), g(&f1a, &i2a), frac, half, two, two_half, one_half);
    let osc = s0 + (s1 - s0) * ff;
    phase = phase + inc;
    phase = phase.simd_ge(one).select(phase - one, phase);
    let (ic1, ic2, low) = svf_lp!(osc, cutoff, resonance, ic1, ic2, one, two, pi, third, two_15, seventeen);
    (phase, ic1, ic2, low)
}

#[inline(always)]
fn voice_x8<S: Simd>(
    simd: S,
    mut phase: f32x8<S>,
    inc: f32x8<S>,
    frame: f32x8<S>,
    cutoff: f32x8<S>,
    resonance: f32x8<S>,
    ic1: f32x8<S>,
    ic2: f32x8<S>,
    table: &[f32],
) -> (f32x8<S>, f32x8<S>, f32x8<S>, f32x8<S>) {
    let half = f32x8::splat(simd, 0.5);
    let one = f32x8::splat(simd, 1.0);
    let two = f32x8::splat(simd, 2.0);
    let two_half = f32x8::splat(simd, 2.5);
    let one_half = f32x8::splat(simd, 1.5);
    let pi = f32x8::splat(simd, PI);
    let third = f32x8::splat(simd, THIRD);
    let two_15 = f32x8::splat(simd, TWO_15);
    let seventeen = f32x8::splat(simd, SEVENTEEN_315);
    let table_len = f32x8::splat(simd, TABLE_LEN as f32);
    let mask = i32x8::splat(simd, TABLE_MASK);
    let one_i = i32x8::splat(simd, 1);
    let two_i = i32x8::splat(simd, 2);
    let frame_max = f32x8::splat(simd, FRAME_MAX);
    let zero = f32x8::splat(simd, 0.0);
    let last_frame = i32x8::splat(simd, 3);

    let pos = phase * table_len;
    let i = trunc_f32x8(simd, pos);
    let frac = pos - i;
    let i0 = i.to_int::<i32x8<S>>() & mask;
    let im1 = (i0 - one_i) & mask;
    let i1 = (i0 + one_i) & mask;
    let i2 = (i0 + two_i) & mask;
    let frame = frame.min(frame_max).max(zero);
    let fi = trunc_f32x8(simd, frame);
    let ff = frame - fi;
    let f0 = fi.to_int::<i32x8<S>>();
    let f1 = (f0 + one_i).min(last_frame);
    let f0a = indices_from_i32::<8>(f0.into());
    let f1a = indices_from_i32::<8>(f1.into());
    let im1a = indices_from_i32::<8>(im1.into());
    let i0a = indices_from_i32::<8>(i0.into());
    let i1a = indices_from_i32::<8>(i1.into());
    let i2a = indices_from_i32::<8>(i2.into());
    let g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
        f32x8::from_slice(simd, &gather_lanes(table, frames, indices, 8, 8)[..8])
    };
    let s0 = hermite4!(g(&f0a, &im1a), g(&f0a, &i0a), g(&f0a, &i1a), g(&f0a, &i2a), frac, half, two, two_half, one_half);
    let s1 = hermite4!(g(&f1a, &im1a), g(&f1a, &i0a), g(&f1a, &i1a), g(&f1a, &i2a), frac, half, two, two_half, one_half);
    let osc = s0 + (s1 - s0) * ff;
    phase = phase + inc;
    phase = phase.simd_ge(one).select(phase - one, phase);
    let (ic1, ic2, low) = svf_lp!(osc, cutoff, resonance, ic1, ic2, one, two, pi, third, two_15, seventeen);
    (phase, ic1, ic2, low)
}

#[inline(always)]
fn voice_x16<S: Simd>(
    simd: S,
    mut phase: f32x16<S>,
    inc: f32x16<S>,
    frame: f32x16<S>,
    cutoff: f32x16<S>,
    resonance: f32x16<S>,
    ic1: f32x16<S>,
    ic2: f32x16<S>,
    table: &[f32],
) -> (f32x16<S>, f32x16<S>, f32x16<S>, f32x16<S>) {
    let half = f32x16::splat(simd, 0.5);
    let one = f32x16::splat(simd, 1.0);
    let two = f32x16::splat(simd, 2.0);
    let two_half = f32x16::splat(simd, 2.5);
    let one_half = f32x16::splat(simd, 1.5);
    let pi = f32x16::splat(simd, PI);
    let third = f32x16::splat(simd, THIRD);
    let two_15 = f32x16::splat(simd, TWO_15);
    let seventeen = f32x16::splat(simd, SEVENTEEN_315);
    let table_len = f32x16::splat(simd, TABLE_LEN as f32);
    let mask = i32x16::splat(simd, TABLE_MASK);
    let one_i = i32x16::splat(simd, 1);
    let two_i = i32x16::splat(simd, 2);
    let frame_max = f32x16::splat(simd, FRAME_MAX);
    let zero = f32x16::splat(simd, 0.0);
    let last_frame = i32x16::splat(simd, 3);

    let pos = phase * table_len;
    let i = trunc_f32x16(simd, pos);
    let frac = pos - i;
    let i0 = i.to_int::<i32x16<S>>() & mask;
    let im1 = (i0 - one_i) & mask;
    let i1 = (i0 + one_i) & mask;
    let i2 = (i0 + two_i) & mask;
    let frame = frame.min(frame_max).max(zero);
    let fi = trunc_f32x16(simd, frame);
    let ff = frame - fi;
    let f0 = fi.to_int::<i32x16<S>>();
    let f1 = (f0 + one_i).min(last_frame);
    let f0a = indices_from_i32::<16>(f0.into());
    let f1a = indices_from_i32::<16>(f1.into());
    let im1a = indices_from_i32::<16>(im1.into());
    let i0a = indices_from_i32::<16>(i0.into());
    let i1a = indices_from_i32::<16>(i1.into());
    let i2a = indices_from_i32::<16>(i2.into());
    let g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
        f32x16::from_slice(simd, &gather_lanes(table, frames, indices, 16, 16))
    };
    let s0 = hermite4!(g(&f0a, &im1a), g(&f0a, &i0a), g(&f0a, &i1a), g(&f0a, &i2a), frac, half, two, two_half, one_half);
    let s1 = hermite4!(g(&f1a, &im1a), g(&f1a, &i0a), g(&f1a, &i1a), g(&f1a, &i2a), frac, half, two, two_half, one_half);
    let osc = s0 + (s1 - s0) * ff;
    phase = phase + inc;
    phase = phase.simd_ge(one).select(phase - one, phase);
    let (ic1, ic2, low) = svf_lp!(osc, cutoff, resonance, ic1, ic2, one, two, pi, third, two_15, seventeen);
    (phase, ic1, ic2, low)
}
