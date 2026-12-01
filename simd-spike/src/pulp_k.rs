// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! `pulp` kernel at the crate's natural width.
//!
//! `Arch` on x86 only dispatches Scalar, AVX2 (`V3`) and, with the `x86-v4`
//! feature this spike turns on, AVX-512. SSE2 exists in the crate but is not
//! part of that enum, so a portable plugin would run scalar code on anything
//! older than AVX2 unless we wrote a custom dispatcher.

use core::sync::atomic::{AtomicUsize, Ordering};

use pulp::{Arch, Simd, WithSimd};

use crate::kernel::{
    Block, Chunk, FRAME_MAX, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23,
    TWO_15, gather_lanes,
};

pub static LANES: AtomicUsize = AtomicUsize::new(0);

struct Job<'a> {
    phase: &'a mut [f32],
    phase_inc: &'a [f32],
    frame: &'a [f32],
    cutoff: &'a [f32],
    resonance: &'a [f32],
    ic1eq: &'a mut [f32],
    ic2eq: &'a mut [f32],
    table: &'a [f32],
    out: &'a mut [f32],
    n_samples: usize,
}

impl WithSimd for Job<'_> {
    type Output = ();

    #[inline(always)]
    fn with_simd<S: Simd>(self, simd: S) -> Self::Output {
        let lanes = core::mem::size_of::<S::f32s>() / core::mem::size_of::<f32>();
        LANES.store(lanes, Ordering::Relaxed);
        assert!(lanes <= MAX_LANES, "spike buffer is 16 lanes");
        let table = self.table;
        let n_samples = self.n_samples;
        let voices = self.phase.len();
        let mut base = 0;
        while base < voices {
            let live = (voices - base).min(lanes);
            let mut chunk = Chunk {
                phase: [0.0; MAX_LANES],
                inc: [0.0; MAX_LANES],
                frame: [0.0; MAX_LANES],
                cutoff: [0.0; MAX_LANES],
                resonance: [0.0; MAX_LANES],
                ic1: [0.0; MAX_LANES],
                ic2: [0.0; MAX_LANES],
                n: live,
            };
            chunk.phase[..live].copy_from_slice(&self.phase[base..base + live]);
            chunk.inc[..live].copy_from_slice(&self.phase_inc[base..base + live]);
            chunk.frame[..live].copy_from_slice(&self.frame[base..base + live]);
            chunk.cutoff[..live].copy_from_slice(&self.cutoff[base..base + live]);
            chunk.resonance[..live].copy_from_slice(&self.resonance[base..base + live]);
            chunk.ic1[..live].copy_from_slice(&self.ic1eq[base..base + live]);
            chunk.ic2[..live].copy_from_slice(&self.ic2eq[base..base + live]);

            let mut phase = simd.partial_load_f32s(&chunk.phase[..lanes]);
            let inc = simd.partial_load_f32s(&chunk.inc[..lanes]);
            let frame = simd.partial_load_f32s(&chunk.frame[..lanes]);
            let cutoff = simd.partial_load_f32s(&chunk.cutoff[..lanes]);
            let resonance = simd.partial_load_f32s(&chunk.resonance[..lanes]);
            let mut ic1 = simd.partial_load_f32s(&chunk.ic1[..lanes]);
            let mut ic2 = simd.partial_load_f32s(&chunk.ic2[..lanes]);

            let half = simd.splat_f32s(0.5);
            let one = simd.splat_f32s(1.0);
            let two = simd.splat_f32s(2.0);
            let two_half = simd.splat_f32s(2.5);
            let one_half = simd.splat_f32s(1.5);
            let pi = simd.splat_f32s(PI);
            let third = simd.splat_f32s(THIRD);
            let two_15 = simd.splat_f32s(TWO_15);
            let seventeen = simd.splat_f32s(SEVENTEEN_315);
            let table_len = simd.splat_f32s(TABLE_LEN as f32);
            let two23 = simd.splat_f32s(TWO23);
            let frame_max = simd.splat_f32s(FRAME_MAX);
            let zero = simd.splat_f32s(0.0);

            for sample in 0..n_samples {
                let pos = simd.mul_f32s(phase, table_len);
                let rounded = simd.sub_f32s(simd.add_f32s(pos, two23), two23);
                let i = simd.select_f32s(
                    simd.greater_than_f32s(rounded, pos),
                    simd.sub_f32s(rounded, one),
                    rounded,
                );
                let frac = simd.sub_f32s(pos, i);
                let frame_c = simd.min_f32s(simd.max_f32s(frame, zero), frame_max);
                let frame_rounded = simd.sub_f32s(simd.add_f32s(frame_c, two23), two23);
                let fi = simd.select_f32s(
                    simd.greater_than_f32s(frame_rounded, frame_c),
                    simd.sub_f32s(frame_rounded, one),
                    frame_rounded,
                );
                let ff = simd.sub_f32s(frame_c, fi);

                let mut i_tmp = [0.0; MAX_LANES];
                let mut fi_tmp = [0.0; MAX_LANES];
                simd.partial_store_f32s(&mut i_tmp[..lanes], i);
                simd.partial_store_f32s(&mut fi_tmp[..lanes], fi);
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
                    gather_vec(simd, table, frames, indices, lanes, live)
                };
                let ym1 = load_g(&f0s, &im1s);
                let y0 = load_g(&f0s, &i0s);
                let y1 = load_g(&f0s, &i1s);
                let y2 = load_g(&f0s, &i2s);
                let c1 = simd.mul_f32s(half, simd.sub_f32s(y1, ym1));
                let c2 = simd.sub_f32s(
                    simd.sub_f32s(
                        simd.add_f32s(ym1, simd.mul_f32s(two, y1)),
                        simd.mul_f32s(two_half, y0),
                    ),
                    simd.mul_f32s(half, y2),
                );
                let c3 = simd.add_f32s(
                    simd.mul_f32s(half, simd.sub_f32s(y2, ym1)),
                    simd.mul_f32s(one_half, simd.sub_f32s(y0, y1)),
                );
                let s0 = simd.mul_add_f32s(
                    simd.mul_add_f32s(simd.mul_add_f32s(c3, frac, c2), frac, c1),
                    frac,
                    y0,
                );
                let ym1 = load_g(&f1s, &im1s);
                let y0 = load_g(&f1s, &i0s);
                let y1 = load_g(&f1s, &i1s);
                let y2 = load_g(&f1s, &i2s);
                let c1 = simd.mul_f32s(half, simd.sub_f32s(y1, ym1));
                let c2 = simd.sub_f32s(
                    simd.sub_f32s(
                        simd.add_f32s(ym1, simd.mul_f32s(two, y1)),
                        simd.mul_f32s(two_half, y0),
                    ),
                    simd.mul_f32s(half, y2),
                );
                let c3 = simd.add_f32s(
                    simd.mul_f32s(half, simd.sub_f32s(y2, ym1)),
                    simd.mul_f32s(one_half, simd.sub_f32s(y0, y1)),
                );
                let s1 = simd.mul_add_f32s(
                    simd.mul_add_f32s(simd.mul_add_f32s(c3, frac, c2), frac, c1),
                    frac,
                    y0,
                );
                let osc = simd.add_f32s(s0, simd.mul_f32s(simd.sub_f32s(s1, s0), ff));

                phase = simd.add_f32s(phase, inc);
                phase = simd.select_f32s(
                    simd.greater_than_or_equal_f32s(phase, one),
                    simd.sub_f32s(phase, one),
                    phase,
                );

                let g = {
                    let z = simd.mul_f32s(cutoff, pi);
                    let z2 = simd.mul_f32s(z, z);
                    simd.mul_f32s(
                        z,
                        simd.add_f32s(
                            one,
                            simd.mul_f32s(
                                z2,
                                simd.add_f32s(
                                    third,
                                    simd.mul_f32s(
                                        z2,
                                        simd.add_f32s(two_15, simd.mul_f32s(z2, seventeen)),
                                    ),
                                ),
                            ),
                        ),
                    )
                };
                let k = simd.mul_f32s(two, simd.sub_f32s(one, resonance));
                let a1 = simd.div_f32s(
                    one,
                    simd.add_f32s(one, simd.mul_f32s(g, simd.add_f32s(g, k))),
                );
                let a2 = simd.mul_f32s(g, a1);
                let a3 = simd.mul_f32s(g, a2);
                let v3 = simd.sub_f32s(osc, ic2);
                let v1 = simd.add_f32s(simd.mul_f32s(a1, ic1), simd.mul_f32s(a2, v3));
                let v2 = simd.add_f32s(
                    simd.add_f32s(ic2, simd.mul_f32s(a2, ic1)),
                    simd.mul_f32s(a3, v3),
                );
                ic1 = simd.sub_f32s(simd.mul_f32s(two, v1), ic1);
                ic2 = simd.sub_f32s(simd.mul_f32s(two, v2), ic2);

                let mut low = [0.0; MAX_LANES];
                simd.partial_store_f32s(&mut low[..lanes], v2);
                let out_at = sample * voices + base;
                self.out[out_at..out_at + live].copy_from_slice(&low[..live]);
            }

            let mut stored = [0.0; MAX_LANES];
            simd.partial_store_f32s(&mut stored[..lanes], phase);
            self.phase[base..base + live].copy_from_slice(&stored[..live]);
            simd.partial_store_f32s(&mut stored[..lanes], ic1);
            self.ic1eq[base..base + live].copy_from_slice(&stored[..live]);
            simd.partial_store_f32s(&mut stored[..lanes], ic2);
            self.ic2eq[base..base + live].copy_from_slice(&stored[..live]);
            base += live;
        }
    }
}

#[inline(never)]
pub fn process(block: &mut Block<'_>) {
    let job = Job {
        phase: &mut *block.phase,
        phase_inc: block.phase_inc,
        frame: block.frame,
        cutoff: block.cutoff,
        resonance: block.resonance,
        ic1eq: &mut *block.ic1eq,
        ic2eq: &mut *block.ic2eq,
        table: block.table,
        out: &mut *block.out,
        n_samples: block.n_samples,
    };
    Arch::new().dispatch(job);
}

pub fn arch_name() -> String {
    format!("{:?}", Arch::new())
}

#[inline(always)]
fn gather_vec<S: Simd>(
    simd: S,
    table: &[f32],
    frames: &[i32; MAX_LANES],
    indices: &[i32; MAX_LANES],
    lanes: usize,
    live: usize,
) -> S::f32s {
    simd.partial_load_f32s(&gather_lanes(table, frames, indices, lanes, live)[..lanes])
}
