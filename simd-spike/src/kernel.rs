// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! 8 or 16 voices of a wavetable oscillator plus a state-variable filter.
//!
//! One voice occupies one lane. The oscillator is a 2048-point table, four
//! frames, cubic Hermite in the frame and a linear crossfade between frames.
//! The filter is a TPT state-variable lowpass with per-sample coefficients,
//! which is the audio-rate modulation case the engine has to survive.
//!
//! Gathers are scalar lane loads. NEON has no gather, and on Zen (a reference
//! machine in the plan) hardware gather is slower than separate loads. Doing
//! the same loads in every backend keeps the comparison on arithmetic,
//! dispatch and register width.

pub const TABLE_LEN: usize = 2048;
pub const TABLE_MASK: i32 = (TABLE_LEN as i32) - 1;
pub const N_FRAMES: usize = 4;
/// Largest frame position that still has a next frame inside the table.
pub const FRAME_MAX: f32 = (N_FRAMES as f32) - 1.0 - (1.0 / TABLE_LEN as f32);
pub const TWO23: f32 = 8_388_608.0;
pub const PI: f32 = core::f32::consts::PI;
pub const THIRD: f32 = 1.0 / 3.0;
pub const TWO_15: f32 = 2.0 / 15.0;
pub const SEVENTEEN_315: f32 = 17.0 / 315.0;
pub const BLOCK: usize = 128;
pub const MAX_LANES: usize = 16;

#[derive(Clone)]
pub struct Bank<const N: usize> {
    pub phase: [f32; N],
    pub phase_inc: [f32; N],
    pub frame: [f32; N],
    pub cutoff: [f32; N],
    pub resonance: [f32; N],
    pub ic1eq: [f32; N],
    pub ic2eq: [f32; N],
}

impl<const N: usize> Bank<N> {
    pub fn demo() -> Self {
        let mut bank = Self {
            phase: [0.0; N],
            phase_inc: [0.0; N],
            frame: [0.0; N],
            cutoff: [0.0; N],
            resonance: [0.0; N],
            ic1eq: [0.0; N],
            ic2eq: [0.0; N],
        };
        for voice in 0..N {
            let t = voice as f32 / N as f32;
            bank.phase[voice] = t * 0.97;
            // About 100 Hz to 2.5 kHz at 48 kHz. Always well below 1 cycle/sample,
            // so a single wrap per sample is exact.
            bank.phase_inc[voice] = 0.002 + t * 0.05;
            bank.frame[voice] = t * 2.5;
            bank.cutoff[voice] = 0.02 + t * 0.12;
            bank.resonance[voice] = 0.15 + t * 0.55;
        }
        bank
    }

    pub fn block<'a>(
        &'a mut self,
        table: &'a [f32],
        out: &'a mut [f32],
        n_samples: usize,
    ) -> Block<'a> {
        Block {
            phase: &mut self.phase,
            phase_inc: &self.phase_inc,
            frame: &self.frame,
            cutoff: &self.cutoff,
            resonance: &self.resonance,
            ic1eq: &mut self.ic1eq,
            ic2eq: &mut self.ic2eq,
            table,
            out,
            n_samples,
        }
    }
}

pub struct Block<'a> {
    pub phase: &'a mut [f32],
    pub phase_inc: &'a [f32],
    pub frame: &'a [f32],
    pub cutoff: &'a [f32],
    pub resonance: &'a [f32],
    pub ic1eq: &'a mut [f32],
    pub ic2eq: &'a mut [f32],
    pub table: &'a [f32],
    pub out: &'a mut [f32],
    pub n_samples: usize,
}

/// Lifetime-free view used by macros that cannot name an elided lifetime.
#[derive(Clone, Copy)]
pub struct RawBlock {
    pub phase: *mut f32,
    pub phase_inc: *const f32,
    pub frame: *const f32,
    pub cutoff: *const f32,
    pub resonance: *const f32,
    pub ic1: *mut f32,
    pub ic2: *mut f32,
    pub table: *const f32,
    pub out: *mut f32,
    pub voices: usize,
    pub n_samples: usize,
}

impl Block<'_> {
    pub fn raw(&mut self) -> RawBlock {
        RawBlock {
            phase: self.phase.as_mut_ptr(),
            phase_inc: self.phase_inc.as_ptr(),
            frame: self.frame.as_ptr(),
            cutoff: self.cutoff.as_ptr(),
            resonance: self.resonance.as_ptr(),
            ic1: self.ic1eq.as_mut_ptr(),
            ic2: self.ic2eq.as_mut_ptr(),
            table: self.table.as_ptr(),
            out: self.out.as_mut_ptr(),
            voices: self.phase.len(),
            n_samples: self.n_samples,
        }
    }
}

/// Voice state for one SIMD chunk, copied out so the sample loop can keep it
/// in registers. `n` is the number of live voices; lanes above `n` stay zero.
pub struct Chunk {
    pub phase: [f32; MAX_LANES],
    pub inc: [f32; MAX_LANES],
    pub frame: [f32; MAX_LANES],
    pub cutoff: [f32; MAX_LANES],
    pub resonance: [f32; MAX_LANES],
    pub ic1: [f32; MAX_LANES],
    pub ic2: [f32; MAX_LANES],
    pub n: usize,
}

impl Chunk {
    pub fn load(block: &Block<'_>, base: usize, n: usize) -> Self {
        let mut chunk = Self {
            phase: [0.0; MAX_LANES],
            inc: [0.0; MAX_LANES],
            frame: [0.0; MAX_LANES],
            cutoff: [0.0; MAX_LANES],
            resonance: [0.0; MAX_LANES],
            ic1: [0.0; MAX_LANES],
            ic2: [0.0; MAX_LANES],
            n,
        };
        chunk.phase[..n].copy_from_slice(&block.phase[base..base + n]);
        chunk.inc[..n].copy_from_slice(&block.phase_inc[base..base + n]);
        chunk.frame[..n].copy_from_slice(&block.frame[base..base + n]);
        chunk.cutoff[..n].copy_from_slice(&block.cutoff[base..base + n]);
        chunk.resonance[..n].copy_from_slice(&block.resonance[base..base + n]);
        chunk.ic1[..n].copy_from_slice(&block.ic1eq[base..base + n]);
        chunk.ic2[..n].copy_from_slice(&block.ic2eq[base..base + n]);
        chunk
    }

    pub fn store_state(&self, block: &mut Block<'_>, base: usize) {
        let n = self.n;
        block.phase[base..base + n].copy_from_slice(&self.phase[..n]);
        block.ic1eq[base..base + n].copy_from_slice(&self.ic1[..n]);
        block.ic2eq[base..base + n].copy_from_slice(&self.ic2[..n]);
    }
}

pub fn make_table() -> Vec<f32> {
    let mut samples = vec![0.0; N_FRAMES * TABLE_LEN];
    for frame in 0..N_FRAMES {
        for i in 0..TABLE_LEN {
            let p = i as f32 / TABLE_LEN as f32;
            let harmonic = 1.0 + frame as f32;
            let phase = (p * harmonic).fract();
            // A saw plus a quieter second harmonic. Pure arithmetic, so the
            // table is bit-identical on x86-64 and aarch64.
            let saw = 2.0 * phase - 1.0;
            let second = 2.0 * (phase * 2.0).fract() - 1.0;
            samples[frame * TABLE_LEN + i] = saw * 0.6 + second * 0.2;
        }
    }
    samples
}

#[inline(always)]
pub fn trunc_pos(x: f32) -> f32 {
    let rounded = (x + TWO23) - TWO23;
    if rounded > x {
        rounded - 1.0
    } else {
        rounded
    }
}

#[inline(always)]
fn at(table: &[f32], frame: i32, index: i32) -> f32 {
    table[frame as usize * TABLE_LEN + index as usize]
}

/// One voice, one sample. This is the numeric reference.
#[inline(always)]
pub fn step(
    mut phase: f32,
    phase_inc: f32,
    frame: f32,
    cutoff: f32,
    resonance: f32,
    ic1: f32,
    ic2: f32,
    table: &[f32],
) -> (f32, f32, f32, f32) {
    let pos = phase * TABLE_LEN as f32;
    let i = trunc_pos(pos);
    let frac = pos - i;
    let i0 = (i as i32) & TABLE_MASK;
    let im1 = (i0 - 1) & TABLE_MASK;
    let i1 = (i0 + 1) & TABLE_MASK;
    let i2 = (i0 + 2) & TABLE_MASK;
    let frame = frame.clamp(0.0, FRAME_MAX);
    let fi = trunc_pos(frame);
    let ff = frame - fi;
    let f0 = fi as i32;
    let f1 = (f0 + 1).min(N_FRAMES as i32 - 1);
    let half = 0.5;
    let s0 = hermite4!(
        at(table, f0, im1),
        at(table, f0, i0),
        at(table, f0, i1),
        at(table, f0, i2),
        frac,
        half,
        2.0,
        2.5,
        1.5
    );
    let s1 = hermite4!(
        at(table, f1, im1),
        at(table, f1, i0),
        at(table, f1, i1),
        at(table, f1, i2),
        frac,
        half,
        2.0,
        2.5,
        1.5
    );
    let osc = s0 + (s1 - s0) * ff;
    phase += phase_inc;
    if phase >= 1.0 {
        phase -= 1.0;
    }
    let (ic1, ic2, low) = svf_lp!(
        osc,
        cutoff,
        resonance,
        ic1,
        ic2,
        1.0,
        2.0,
        PI,
        THIRD,
        TWO_15,
        SEVENTEEN_315
    );
    (phase, ic1, ic2, low)
}

/// Scalar reference: the inner loop walks samples of one voice, which is the
/// dependency chain a compiler does not vectorise across voices.
#[inline(never)]
pub fn process_scalar(block: &mut Block<'_>) {
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    for voice in 0..voices {
        let inc = block.phase_inc[voice];
        let frame = block.frame[voice];
        let cutoff = block.cutoff[voice];
        let resonance = block.resonance[voice];
        let mut phase = block.phase[voice];
        let mut ic1 = block.ic1eq[voice];
        let mut ic2 = block.ic2eq[voice];
        for sample in 0..n_samples {
            let (next_phase, next_ic1, next_ic2, low) = step(
                phase,
                inc,
                frame,
                cutoff,
                resonance,
                ic1,
                ic2,
                block.table,
            );
            phase = next_phase;
            ic1 = next_ic1;
            ic2 = next_ic2;
            block.out[sample * voices + voice] = low;
        }
        block.phase[voice] = phase;
        block.ic1eq[voice] = ic1;
        block.ic2eq[voice] = ic2;
    }
}

/// SoA loop with the voice axis innermost, which is the shape LLVM can
/// autovectorise. `inline(always)` so a `target_feature` caller actually
/// recompiles it for that ISA.
#[inline(always)]
pub fn autovec_body(block: &mut Block<'_>) {
    let voices = block.phase.len();
    let n_samples = block.n_samples;
    for sample in 0..n_samples {
        for voice in 0..voices {
            let (phase, ic1, ic2, low) = step(
                block.phase[voice],
                block.phase_inc[voice],
                block.frame[voice],
                block.cutoff[voice],
                block.resonance[voice],
                block.ic1eq[voice],
                block.ic2eq[voice],
                block.table,
            );
            block.phase[voice] = phase;
            block.ic1eq[voice] = ic1;
            block.ic2eq[voice] = ic2;
            block.out[sample * voices + voice] = low;
        }
    }
}

#[inline(never)]
pub fn process_autovec_baseline(block: &mut Block<'_>) {
    autovec_body(block);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx2,fma")]
#[inline(never)]
pub unsafe fn process_autovec_avx2(block: &mut Block<'_>) {
    autovec_body(block);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx512f,avx512dq,avx512bw,avx512vl,avx512cd,fma")]
#[inline(never)]
pub unsafe fn process_autovec_avx512(block: &mut Block<'_>) {
    autovec_body(block);
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline(never)]
pub unsafe fn process_autovec_neon(block: &mut Block<'_>) {
    autovec_body(block);
}

/// Runtime-dispatched autovectorised kernel. `multiversion` clones the body;
/// the body is inlined into each clone via `autovec_body`.
#[multiversion::multiversion(targets(
    "x86_64+sse2",
    "x86_64+avx2+fma",
    "x86_64+avx512f+avx512dq+avx512bw+avx512vl+fma",
    "aarch64+neon"
))]
pub fn process_autovec_dispatch(block: &mut Block<'_>) {
    autovec_body(block);
}

pub fn max_abs_diff(reference: &[f32], candidate: &[f32]) -> f32 {
    reference
        .iter()
        .zip(candidate)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max)
}

pub fn checksum(samples: &[f32]) -> f64 {
    samples.iter().map(|sample| f64::from(*sample)).sum()
}

/// Gather `lanes` samples. Lanes at or above `live` read table index 0.
#[inline(always)]
pub fn gather_lanes(table: &[f32], frames: &[i32; MAX_LANES], indices: &[i32; MAX_LANES], lanes: usize, live: usize) -> [f32; MAX_LANES] {
    let mut out = [0.0; MAX_LANES];
    for lane in 0..lanes {
        if lane < live {
            let frame = frames[lane] as usize;
            let index = indices[lane] as usize;
            out[lane] = table[frame * TABLE_LEN + index];
        } else {
            out[lane] = table[0];
        }
    }
    out
}

// Silence the unused-import warning when a backend does not call tan_pi_poly
// directly. The SVF macro calls it.
#[allow(dead_code)]
fn _macros_are_used() {
    let _ = tan_pi_poly!(0.1_f32, PI, 1.0, THIRD, TWO_15, SEVENTEEN_315);
}
