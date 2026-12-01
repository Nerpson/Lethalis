// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! `macerator` kernel at the hardware width selected by `#[with_simd]`.
//!
//! The x86 backends are SSE4.2, AVX2 and AVX-512. There is no SSE2 backend;
//! the crate's own notes say SSE2 falls through to autovectorised scalar code.

use core::sync::atomic::{AtomicUsize, Ordering};

use macerator::{Scalar, Simd, Vector};

use crate::kernel::{
    Block, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23, TWO_15, FRAME_MAX,
    gather_lanes,
};

pub static LANES: AtomicUsize = AtomicUsize::new(0);

#[macerator::with_simd]
pub fn process<S: Simd>(block: &mut Block<'_>) {
    let lanes = f32::lanes::<S>();
    LANES.store(lanes, Ordering::Relaxed);
    assert!(lanes <= MAX_LANES, "spike buffer is 16 lanes");
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    let table = block.table;
    let mut base = 0;
    while base < voices {
        let live = (voices - base).min(lanes);
        let mut phase_a = [0.0; MAX_LANES];
        let mut inc_a = [0.0; MAX_LANES];
        let mut frame_a = [0.0; MAX_LANES];
        let mut cut_a = [0.0; MAX_LANES];
        let mut res_a = [0.0; MAX_LANES];
        let mut ic1_a = [0.0; MAX_LANES];
        let mut ic2_a = [0.0; MAX_LANES];
        phase_a[..live].copy_from_slice(&block.phase[base..base + live]);
        inc_a[..live].copy_from_slice(&block.phase_inc[base..base + live]);
        frame_a[..live].copy_from_slice(&block.frame[base..base + live]);
        cut_a[..live].copy_from_slice(&block.cutoff[base..base + live]);
        res_a[..live].copy_from_slice(&block.resonance[base..base + live]);
        ic1_a[..live].copy_from_slice(&block.ic1eq[base..base + live]);
        ic2_a[..live].copy_from_slice(&block.ic2eq[base..base + live]);

        let mut phase = Vector::<S, f32>::load(&phase_a[..lanes]);
        let inc = Vector::<S, f32>::load(&inc_a[..lanes]);
        let frame = Vector::<S, f32>::load(&frame_a[..lanes]);
        let cutoff = Vector::<S, f32>::load(&cut_a[..lanes]);
        let resonance = Vector::<S, f32>::load(&res_a[..lanes]);
        let mut ic1 = Vector::<S, f32>::load(&ic1_a[..lanes]);
        let mut ic2 = Vector::<S, f32>::load(&ic2_a[..lanes]);

        let half = 0.5f32.splat();
        let one = 1.0f32.splat();
        let two = 2.0f32.splat();
        let two_half = 2.5f32.splat();
        let one_half = 1.5f32.splat();
        let pi = PI.splat();
        let third = THIRD.splat();
        let two_15 = TWO_15.splat();
        let seventeen = SEVENTEEN_315.splat();
        let table_len = (TABLE_LEN as f32).splat();
        let two23 = TWO23.splat();
        let frame_max = FRAME_MAX.splat();
        let zero = 0.0f32.splat();

        for sample in 0..n_samples {
            let pos = phase * table_len;
            let rounded = (pos + two23) - two23;
            let i = rounded.gt(pos).select(rounded - one, rounded);
            let frac = pos - i;
            let frame_c = frame.max(zero).min(frame_max);
            let frame_rounded = (frame_c + two23) - two23;
            let fi = frame_rounded.gt(frame_c).select(frame_rounded - one, frame_rounded);
            let ff = frame_c - fi;

            let mut i_tmp = [0.0; MAX_LANES];
            let mut fi_tmp = [0.0; MAX_LANES];
            i.store(&mut i_tmp[..lanes]);
            fi.store(&mut fi_tmp[..lanes]);
            let mut i0s = [0; MAX_LANES];
            let mut im1s = [0; MAX_LANES];
            let mut i1s = [0; MAX_LANES];
            let mut i2s = [0; MAX_LANES];
            let mut f0s = [0; MAX_LANES];
            let mut f1s = [0; MAX_LANES];
            for lane in 0..live {
                let i0 = (i_tmp[lane] as i32) & TABLE_MASK;
                i0s[lane] = i0;
                im1s[lane] = (i0 - 1) & TABLE_MASK;
                i1s[lane] = (i0 + 1) & TABLE_MASK;
                i2s[lane] = (i0 + 2) & TABLE_MASK;
                let f0 = fi_tmp[lane] as i32;
                f0s[lane] = f0;
                f1s[lane] = (f0 + 1).min(3);
            }
            let load_g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
                gather_v::<S>(table, frames, indices, lanes, live)
            };
            let s0 = hermite(load_g(&f0s, &im1s), load_g(&f0s, &i0s), load_g(&f0s, &i1s), load_g(&f0s, &i2s), frac, half, two, two_half, one_half);
            let s1 = hermite(load_g(&f1s, &im1s), load_g(&f1s, &i0s), load_g(&f1s, &i1s), load_g(&f1s, &i2s), frac, half, two, two_half, one_half);
            let osc = s0 + (s1 - s0) * ff;

            phase = phase + inc;
            phase = phase.ge(one).select(phase - one, phase);

            let z = cutoff * pi;
            let z2 = z * z;
            let g = z * (one + z2 * (third + z2 * (two_15 + z2 * seventeen)));
            let k = two * (one - resonance);
            let a1 = one / (one + g * (g + k));
            let a2 = g * a1;
            let a3 = g * a2;
            let v3 = osc - ic2;
            let v1 = a1 * ic1 + a2 * v3;
            let v2 = ic2 + a2 * ic1 + a3 * v3;
            ic1 = two * v1 - ic1;
            ic2 = two * v2 - ic2;

            let mut low = [0.0; MAX_LANES];
            v2.store(&mut low[..lanes]);
            let out_at = sample * voices + base;
            block.out[out_at..out_at + live].copy_from_slice(&low[..live]);
        }

        let mut stored = [0.0; MAX_LANES];
        phase.store(&mut stored[..lanes]);
        block.phase[base..base + live].copy_from_slice(&stored[..live]);
        ic1.store(&mut stored[..lanes]);
        block.ic1eq[base..base + live].copy_from_slice(&stored[..live]);
        ic2.store(&mut stored[..lanes]);
        block.ic2eq[base..base + live].copy_from_slice(&stored[..live]);
        base += live;
    }
}

#[inline(always)]
fn gather_v<S: Simd>(
    table: &[f32],
    frames: &[i32; MAX_LANES],
    indices: &[i32; MAX_LANES],
    lanes: usize,
    live: usize,
) -> Vector<S, f32> {
    Vector::<S, f32>::load(&gather_lanes(table, frames, indices, lanes, live)[..lanes])
}

#[inline(always)]
fn hermite<S: Simd>(
    ym1: Vector<S, f32>,
    y0: Vector<S, f32>,
    y1: Vector<S, f32>,
    y2: Vector<S, f32>,
    t: Vector<S, f32>,
    half: Vector<S, f32>,
    two: Vector<S, f32>,
    two_half: Vector<S, f32>,
    one_half: Vector<S, f32>,
) -> Vector<S, f32> {
    let c1 = half * (y1 - ym1);
    let c2 = ym1 - two_half * y0 + two * y1 - half * y2;
    let c3 = half * (y2 - ym1) + one_half * (y0 - y1);
    ((c3 * t + c2) * t + c1) * t + y0
}
