// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! `simdeez` kernel. `simd_unsafe_generate_all` emits SSE2, SSE4.1, AVX2,
//! AVX-512 and NEON copies plus a runtime picker. The picked width is
//! `S::Vf32::WIDTH` (4, 8 or 16).

use core::sync::atomic::{AtomicUsize, Ordering};

use simdeez::prelude::*;

use crate::kernel::{
    Block, RawBlock, FRAME_MAX, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23,
    TWO_15, gather_lanes,
};

pub static LANES: AtomicUsize = AtomicUsize::new(0);

simd_unsafe_generate_all!(
    pub fn process(raw: RawBlock) {
        // SAFETY: `raw` was built by `Block::raw` for this call. The six
        // buffers are distinct fields of that block, and `table` is the
        // wavetable slice. Nothing else aliases them until `process` returns.
        let (phase_s, inc_s, frame_s, cut_s, res_s, ic1_s, ic2_s, table, out) = unsafe {
            (
                std::slice::from_raw_parts_mut(raw.phase, raw.voices),
                std::slice::from_raw_parts(raw.phase_inc, raw.voices),
                std::slice::from_raw_parts(raw.frame, raw.voices),
                std::slice::from_raw_parts(raw.cutoff, raw.voices),
                std::slice::from_raw_parts(raw.resonance, raw.voices),
                std::slice::from_raw_parts_mut(raw.ic1, raw.voices),
                std::slice::from_raw_parts_mut(raw.ic2, raw.voices),
                std::slice::from_raw_parts(raw.table, crate::kernel::N_FRAMES * TABLE_LEN),
                std::slice::from_raw_parts_mut(raw.out, raw.n_samples * raw.voices),
            )
        };
        let width = S::Vf32::WIDTH;
        LANES.store(width, Ordering::Relaxed);
        assert!(width <= MAX_LANES, "spike buffer is 16 lanes");
        let voices = raw.voices;
        let n_samples = raw.n_samples;
        let mut base = 0;
        while base < voices {
            let live = (voices - base).min(width);
            let mut phase_a = [0.0; MAX_LANES];
            let mut inc_a = [0.0; MAX_LANES];
            let mut frame_a = [0.0; MAX_LANES];
            let mut cut_a = [0.0; MAX_LANES];
            let mut res_a = [0.0; MAX_LANES];
            let mut ic1_a = [0.0; MAX_LANES];
            let mut ic2_a = [0.0; MAX_LANES];
            phase_a[..live].copy_from_slice(&phase_s[base..base + live]);
            inc_a[..live].copy_from_slice(&inc_s[base..base + live]);
            frame_a[..live].copy_from_slice(&frame_s[base..base + live]);
            cut_a[..live].copy_from_slice(&cut_s[base..base + live]);
            res_a[..live].copy_from_slice(&res_s[base..base + live]);
            ic1_a[..live].copy_from_slice(&ic1_s[base..base + live]);
            ic2_a[..live].copy_from_slice(&ic2_s[base..base + live]);

            let mut phase = S::Vf32::load_from_slice(&phase_a[..width]);
            let inc = S::Vf32::load_from_slice(&inc_a[..width]);
            let frame = S::Vf32::load_from_slice(&frame_a[..width]);
            let cutoff = S::Vf32::load_from_slice(&cut_a[..width]);
            let resonance = S::Vf32::load_from_slice(&res_a[..width]);
            let mut ic1 = S::Vf32::load_from_slice(&ic1_a[..width]);
            let mut ic2 = S::Vf32::load_from_slice(&ic2_a[..width]);

            let half = S::Vf32::set1(0.5);
            let one = S::Vf32::set1(1.0);
            let two = S::Vf32::set1(2.0);
            let two_half = S::Vf32::set1(2.5);
            let one_half = S::Vf32::set1(1.5);
            let pi = S::Vf32::set1(PI);
            let third = S::Vf32::set1(THIRD);
            let two_15 = S::Vf32::set1(TWO_15);
            let seventeen = S::Vf32::set1(SEVENTEEN_315);
            let table_len = S::Vf32::set1(TABLE_LEN as f32);
            let two23 = S::Vf32::set1(TWO23);
            let frame_max = S::Vf32::set1(FRAME_MAX);
            let zero = S::Vf32::set1(0.0);
            let mask_i = S::Vi32::set1(TABLE_MASK);
            let one_i = S::Vi32::set1(1);
            let two_i = S::Vi32::set1(2);
            let three_i = S::Vi32::set1(3);

            for sample in 0..n_samples {
                let pos = phase * table_len;
                let rounded = (pos + two23) - two23;
                let i = rounded.cmp_gt(pos).blendv(rounded, rounded - one);
                let frac = pos - i;
                let frame_c = frame.max(zero).min(frame_max);
                let frame_rounded = (frame_c + two23) - two23;
                let fi = frame_rounded.cmp_gt(frame_c).blendv(frame_rounded, frame_rounded - one);
                let ff = frame_c - fi;
                let i0 = i.cast_i32() & mask_i;
                let im1 = (i0 - one_i) & mask_i;
                let i1 = (i0 + one_i) & mask_i;
                let i2 = (i0 + two_i) & mask_i;
                let f0 = fi.cast_i32();
                let f1 = (f0 + one_i).min(three_i);

                let mut i0s = [0; MAX_LANES];
                let mut im1s = [0; MAX_LANES];
                let mut i1s = [0; MAX_LANES];
                let mut i2s = [0; MAX_LANES];
                let mut f0s = [0; MAX_LANES];
                let mut f1s = [0; MAX_LANES];
                for lane in 0..live {
                    i0s[lane] = i0[lane];
                    im1s[lane] = im1[lane];
                    i1s[lane] = i1[lane];
                    i2s[lane] = i2[lane];
                    f0s[lane] = f0[lane];
                    f1s[lane] = f1[lane];
                }
                let load_g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
                    S::Vf32::load_from_slice(&gather_lanes(table, frames, indices, width, live)[..width])
                };
                let s0 = hermite_s(load_g(&f0s, &im1s), load_g(&f0s, &i0s), load_g(&f0s, &i1s), load_g(&f0s, &i2s), frac, half, two, two_half, one_half);
                let s1 = hermite_s(load_g(&f1s, &im1s), load_g(&f1s, &i0s), load_g(&f1s, &i1s), load_g(&f1s, &i2s), frac, half, two, two_half, one_half);
                let osc = s0 + (s1 - s0) * ff;

                phase = phase + inc;
                phase = phase.cmp_gte(one).blendv(phase, phase - one);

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
                v2.copy_to_slice(&mut low[..width]);
                let out_at = sample * voices + base;
                out[out_at..out_at + live].copy_from_slice(&low[..live]);
            }

            let mut stored = [0.0; MAX_LANES];
            phase.copy_to_slice(&mut stored[..width]);
            phase_s[base..base + live].copy_from_slice(&stored[..live]);
            ic1.copy_to_slice(&mut stored[..width]);
            ic1_s[base..base + live].copy_from_slice(&stored[..live]);
            ic2.copy_to_slice(&mut stored[..width]);
            ic2_s[base..base + live].copy_from_slice(&stored[..live]);
            base += live;
        }
    }
);

#[inline(always)]
fn hermite_s<V>(ym1: V, y0: V, y1: V, y2: V, t: V, half: V, two: V, two_half: V, one_half: V) -> V
where
    V: Copy
        + core::ops::Add<Output = V>
        + core::ops::Sub<Output = V>
        + core::ops::Mul<Output = V>,
{
    let c1 = half * (y1 - ym1);
    let c2 = ym1 - two_half * y0 + two * y1 - half * y2;
    let c3 = half * (y2 - ym1) + one_half * (y0 - y1);
    ((c3 * t + c2) * t + c1) * t + y0
}

pub fn run(block: &mut Block<'_>) {
    process(block.raw());
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn run_sse2(block: &mut Block<'_>) {
    // SAFETY: every x86-64 CPU has SSE2. The generated function requires it.
    unsafe { process_sse2(block.raw()) }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn run_sse41(block: &mut Block<'_>) {
    // SAFETY: caller has detected SSE4.1.
    unsafe { process_sse41(block.raw()) }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn run_avx2(block: &mut Block<'_>) {
    // SAFETY: caller has detected AVX2 and FMA, which this engine requires.
    unsafe { process_avx2(block.raw()) }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
pub fn run_avx512(block: &mut Block<'_>) {
    // SAFETY: caller has detected AVX-512F, AVX-512BW and AVX-512DQ.
    unsafe { process_avx512(block.raw()) }
}

#[cfg(target_arch = "aarch64")]
pub fn run_neon(block: &mut Block<'_>) {
    // SAFETY: NEON is mandatory on aarch64.
    unsafe { process_neon(block.raw()) }
}
