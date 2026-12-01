// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! `wide` kernel. Types are selected when the `wide` crate itself is compiled,
//! not when the caller has a `target_feature`. In a portable x86-64 build,
//! `f32x8` is two SSE `f32x4` values, not an AVX register.

use wide::{f32x16, f32x4, f32x8, i32x16, i32x4, i32x8};

use crate::kernel::{
    Block, Chunk, FRAME_MAX, MAX_LANES, PI, SEVENTEEN_315, TABLE_LEN, TABLE_MASK, THIRD, TWO23,
    TWO_15, gather_lanes,
};
macro_rules! wide_kernel {
    ($kernel:ident, $voice:ident, $f:ident, $i:ident, $n:literal) => {
        #[inline(never)]
        pub fn $kernel(block: &mut Block<'_>) {
            let voices = block.phase.len();
            let n_samples = block.n_samples;
            let mut base = 0;
            while base + $n <= voices {
                let mut chunk = Chunk::load(block, base, $n);
                let mut phase = load::<$f, $n>(&chunk.phase);
                let inc = load::<$f, $n>(&chunk.inc);
                let frame = load::<$f, $n>(&chunk.frame);
                let cutoff = load::<$f, $n>(&chunk.cutoff);
                let resonance = load::<$f, $n>(&chunk.resonance);
                let mut ic1 = load::<$f, $n>(&chunk.ic1);
                let mut ic2 = load::<$f, $n>(&chunk.ic2);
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
            let i0 = i.trunc_int() & mask;
            let im1 = (i0 - one_i) & mask;
            let i1 = (i0 + one_i) & mask;
            let i2 = (i0 + two_i) & mask;
            let frame = frame.min(frame_max).max(zero);
            let frame_rounded = (frame + two23) - two23;
            let fi = frame_rounded
                .simd_gt(frame)
                .select(frame_rounded - one, frame_rounded);
            let ff = frame - fi;
            let f0 = fi.trunc_int();
            let f1 = (f0 + one_i).min(last_frame);
            let f0a = pad_i32::<$n>(f0.to_array());
            let f1a = pad_i32::<$n>(f1.to_array());
            let im1a = pad_i32::<$n>(im1.to_array());
            let i0a = pad_i32::<$n>(i0.to_array());
            let i1a = pad_i32::<$n>(i1.to_array());
            let i2a = pad_i32::<$n>(i2.to_array());
            let g = |frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES]| {
                load::<$f, $n>(&gather_lanes(table, frames, indices, $n, $n))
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

fn load<T: FromArray, const N: usize>(values: &[f32]) -> T {
    let mut array = T::zeroed();
    AsMut::<[f32]>::as_mut(&mut array)[..N].copy_from_slice(&values[..N]);
    T::from_array(array)
}

fn pad_i32<const N: usize>(values: [i32; N]) -> [i32; MAX_LANES] {
    let mut out = [0; MAX_LANES];
    out[..N].copy_from_slice(&values);
    out
}

/// Tiny helper so the macro can build a `wide` vector without naming the array
/// type at every call. Each `wide` vector implements this locally below.
trait FromArray: Copy {
    type Array: Copy + AsMut<[f32]> + AsRef<[f32]>;
    fn zeroed() -> Self::Array;
    fn from_array(array: Self::Array) -> Self;
}

macro_rules! from_array {
    ($f:ident, $n:literal) => {
        impl FromArray for $f {
            type Array = [f32; $n];
            fn zeroed() -> Self::Array {
                [0.0; $n]
            }
            fn from_array(array: Self::Array) -> Self {
                $f::new(array)
            }
        }
    };
}

from_array!(f32x4, 4);
from_array!(f32x8, 8);
from_array!(f32x16, 16);

wide_kernel!(process_x4, voice_x4, f32x4, i32x4, 4);
wide_kernel!(process_x8, voice_x8, f32x8, i32x8, 8);
wide_kernel!(process_x16, voice_x16, f32x16, i32x16, 16);
