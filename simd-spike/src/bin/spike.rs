// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Run the ADR-0007 kernel on every backend that builds on this target.
//!
//! `spike --check` only compares results to the scalar reference.
//! A full run also reports the median nanoseconds per voice-sample.

use std::hint::black_box;
use std::time::Instant;

use lethalis_simd_spike::fearless;
use lethalis_simd_spike::kernel::{
    Bank, Block, BLOCK, checksum, make_table, max_abs_diff, process_autovec_baseline,
    process_autovec_dispatch, process_scalar,
};
use lethalis_simd_spike::macerator_k;
use lethalis_simd_spike::pulp_k;
#[cfg(not(target_arch = "arm64ec"))]
use lethalis_simd_spike::simdeez_k;
use lethalis_simd_spike::wide_k;

const FAIL_ABS: f32 = 5.0e-3;

fn main() {
    let check_only = std::env::args().any(|arg| arg == "--check");
    let iters: usize = std::env::var("SPIKE_ITERS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2000);
    let repeats: usize = std::env::var("SPIKE_REPEATS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(7);

    println!("host {}", std::env::consts::ARCH);
    println!("rustc {}", rustc_version());
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        println!(
            "features sse2={} sse4.2={} avx2={} fma={} avx512f={} avx512vl={}",
            std::is_x86_feature_detected!("sse2"),
            std::is_x86_feature_detected!("sse4.2"),
            std::is_x86_feature_detected!("avx2"),
            std::is_x86_feature_detected!("fma"),
            std::is_x86_feature_detected!("avx512f"),
            std::is_x86_feature_detected!("avx512vl"),
        );
        println!("fearless {:?}", fearless_simd::Level::new());
        println!("pulp {}", pulp_k::arch_name());
    }
    #[cfg(target_arch = "aarch64")]
    {
        println!("fearless {:?}", fearless_simd::Level::new());
        println!("pulp {}", pulp_k::arch_name());
    }

    let table = make_table();
    let mut failed = false;
    failed |= suite::<8>(&table, check_only, iters, repeats);
    failed |= suite::<16>(&table, check_only, iters, repeats);
    if failed {
        std::process::exit(1);
    }
}

fn suite<const N: usize>(table: &[f32], check_only: bool, iters: usize, repeats: usize) -> bool {
    let initial = Bank::<N>::demo();
    let mut reference_bank = initial.clone();
    let mut reference = vec![0.0; BLOCK * N];
    with_block(&mut reference_bank, table, &mut reference, process_scalar);
    let reference_sum = checksum(&reference);
    println!(
        "reference voices={N} samples={BLOCK} checksum={reference_sum:.8} finite={}",
        reference.iter().all(|sample| sample.is_finite())
    );

    let mut failed = false;
    let mut rows: Vec<Row> = Vec::new();

    let mut add = |row: Row| {
        if row.max_abs > FAIL_ABS || !row.finite {
            failed = true;
            println!("FAIL {row}");
        } else {
            println!("{row}");
        }
        rows.push(row);
    };

    add(measure(
        "scalar",
        "voice-loop",
        N,
        1,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        |block| process_scalar(block),
    ));
    add(measure(
        "autovec",
        "baseline",
        N,
        N,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        |block| process_autovec_baseline(block),
    ));
    add(measure(
        "autovec",
        "multiversion",
        N,
        N,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        |block| process_autovec_dispatch(block),
    ));

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
        add(measure(
            "autovec",
            "avx2+fma",
            N,
            N,
            &initial,
            table,
            &reference,
            check_only,
            iters,
            repeats,
            |block| {
                // SAFETY: AVX2 and FMA were detected just above.
                unsafe { lethalis_simd_spike::kernel::process_autovec_avx2(block) }
            },
        ));
    }
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if std::is_x86_feature_detected!("avx512f") && std::is_x86_feature_detected!("avx512vl") {
        add(measure(
            "autovec",
            "avx512",
            N,
            N,
            &initial,
            table,
            &reference,
            check_only,
            iters,
            repeats,
            |block| {
                // SAFETY: AVX-512F and AVX-512VL were detected just above.
                unsafe { lethalis_simd_spike::kernel::process_autovec_avx512(block) }
            },
        ));
    }
    #[cfg(target_arch = "aarch64")]
    add(measure(
        "autovec",
        "neon",
        N,
        N,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        |block| {
            // SAFETY: NEON is mandatory on aarch64.
            unsafe { lethalis_simd_spike::kernel::process_autovec_neon(block) }
        },
    ));

    add_wide(&mut add, N, &initial, table, &reference, check_only, iters, repeats);
    add_fearless(&mut add, N, &initial, table, &reference, check_only, iters, repeats);
    let mut pulp_row = measure(
        "pulp",
        "dispatch",
        N,
        0,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        pulp_k::process,
    );
    pulp_row.lanes = pulp_k::LANES.load(std::sync::atomic::Ordering::Relaxed);
    add(pulp_row);
    let mut macerator_row = measure(
        "macerator",
        "dispatch",
        N,
        0,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        macerator_k::process,
    );
    macerator_row.lanes = macerator_k::LANES.load(std::sync::atomic::Ordering::Relaxed);
    add(macerator_row);
    #[cfg(not(target_arch = "arm64ec"))]
    {
        let mut simdeez_row = measure(
            "simdeez",
            "dispatch",
            N,
            0,
            &initial,
            table,
            &reference,
            check_only,
            iters,
            repeats,
            simdeez_k::run,
        );
        simdeez_row.lanes = simdeez_k::LANES.load(std::sync::atomic::Ordering::Relaxed);
        add(simdeez_row);
    }

    #[cfg(all(not(target_arch = "arm64ec"), any(target_arch = "x86", target_arch = "x86_64")))]
    {
        // SAFETY: each call is gated by the matching feature detection.
        if std::is_x86_feature_detected!("sse2") {
            add(measure(
                "simdeez",
                "sse2",
                N,
                4,
                &initial,
                table,
                &reference,
                check_only,
                iters,
                repeats,
                simdeez_k::run_sse2,
            ));
        }
        if std::is_x86_feature_detected!("sse4.1") {
            add(measure(
                "simdeez",
                "sse41",
                N,
                4,
                &initial,
                table,
                &reference,
                check_only,
                iters,
                repeats,
                simdeez_k::run_sse41,
            ));
        }
        if std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma") {
            add(measure(
                "simdeez",
                "avx2+fma",
                N,
                8,
                &initial,
                table,
                &reference,
                check_only,
                iters,
                repeats,
                simdeez_k::run_avx2,
            ));
        }
        if std::is_x86_feature_detected!("avx512f")
            && std::is_x86_feature_detected!("avx512bw")
            && std::is_x86_feature_detected!("avx512dq")
        {
            add(measure(
                "simdeez",
                "avx512",
                N,
                16,
                &initial,
                table,
                &reference,
                check_only,
                iters,
                repeats,
                simdeez_k::run_avx512,
            ));
        }
    }
    #[cfg(all(target_arch = "aarch64", not(target_arch = "arm64ec")))]
    add(measure(
        "simdeez",
        "neon",
        N,
        4,
        &initial,
        table,
        &reference,
        check_only,
        iters,
        repeats,
        simdeez_k::run_neon,
    ));

    #[cfg(feature = "nightly-simd")]
    add_stdsimd(&mut add, N, &initial, table, &reference, check_only, iters, repeats);

    let _ = rows;
    failed
}

#[cfg(feature = "nightly-simd")]
fn add_stdsimd<const N: usize>(
    add: &mut impl FnMut(Row),
    voices: usize,
    initial: &Bank<N>,
    table: &[f32],
    reference: &[f32],
    check_only: bool,
    iters: usize,
    repeats: usize,
) {
    use lethalis_simd_spike::stdsimd;
    if N % 4 == 0 {
        add(measure(
            "stdsimd",
            "baseline-x4",
            voices,
            4,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            stdsimd::process_x4,
        ));
    }
    if N % 8 == 0 {
        add(measure(
            "stdsimd",
            "baseline-x8",
            voices,
            8,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            stdsimd::process_x8,
        ));
    }
    if N % 16 == 0 {
        add(measure(
            "stdsimd",
            "baseline-x16",
            voices,
            16,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            stdsimd::process_x16,
        ));
    }
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if N % 8 == 0 && std::is_x86_feature_detected!("avx2") {
        add(measure(
            "stdsimd",
            "avx2-x8",
            voices,
            8,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            |block| unsafe { stdsimd::process_x8_avx2(block) },
        ));
    }
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if N % 16 == 0 && std::is_x86_feature_detected!("avx512f") {
        add(measure(
            "stdsimd",
            "avx512-x16",
            voices,
            16,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            |block| unsafe { stdsimd::process_x16_avx512(block) },
        ));
    }
}

fn add_wide<const N: usize>(
    add: &mut impl FnMut(Row),
    voices: usize,
    initial: &Bank<N>,
    table: &[f32],
    reference: &[f32],
    check_only: bool,
    iters: usize,
    repeats: usize,
) {
    if N % 4 == 0 {
        add(measure(
            "wide",
            "f32x4",
            voices,
            4,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            wide_k::process_x4,
        ));
    }
    if N % 8 == 0 {
        add(measure(
            "wide",
            "f32x8",
            voices,
            8,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            wide_k::process_x8,
        ));
    }
    if N % 16 == 0 {
        add(measure(
            "wide",
            "f32x16",
            voices,
            16,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            wide_k::process_x16,
        ));
    }
}

fn add_fearless<const N: usize>(
    add: &mut impl FnMut(Row),
    voices: usize,
    initial: &Bank<N>,
    table: &[f32],
    reference: &[f32],
    check_only: bool,
    iters: usize,
    repeats: usize,
) {
    let level = fearless_simd::Level::new();
    if N % 4 == 0 {
        add(measure(
            "fearless",
            "dispatch-x4",
            voices,
            4,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            |block| {
                fearless_simd::dispatch!(level, simd => fearless::kernel_x4(simd, block));
            },
        ));
    }
    if N % 8 == 0 {
        add(measure(
            "fearless",
            "dispatch-x8",
            voices,
            8,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            |block| {
                fearless_simd::dispatch!(level, simd => fearless::kernel_x8(simd, block));
            },
        ));
    }
    if N % 16 == 0 {
        add(measure(
            "fearless",
            "dispatch-x16",
            voices,
            16,
            initial,
            table,
            reference,
            check_only,
            iters,
            repeats,
            |block| {
                fearless_simd::dispatch!(level, simd => fearless::kernel_x16(simd, block));
            },
        ));
    }

    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if let Some(sse2) = level.as_sse2() {
            if N % 4 == 0 {
                add(measure(
                    "fearless",
                    "sse2-x4",
                    voices,
                    4,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x4(sse2, block),
                ));
            }
            if N % 8 == 0 {
                add(measure(
                    "fearless",
                    "sse2-x8",
                    voices,
                    8,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x8(sse2, block),
                ));
            }
        }
        if let Some(avx2) = level.as_avx2() {
            if N % 8 == 0 {
                add(measure(
                    "fearless",
                    "avx2-x8",
                    voices,
                    8,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x8(avx2, block),
                ));
            }
            if N % 16 == 0 {
                add(measure(
                    "fearless",
                    "avx2-x16",
                    voices,
                    16,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x16(avx2, block),
                ));
            }
        }
        if let Some(avx512) = level.as_avx512() {
            if N % 16 == 0 {
                add(measure(
                    "fearless",
                    "avx512-x16",
                    voices,
                    16,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x16(avx512, block),
                ));
            }
            if N % 8 == 0 {
                add(measure(
                    "fearless",
                    "avx512-x8",
                    voices,
                    8,
                    initial,
                    table,
                    reference,
                    check_only,
                    iters,
                    repeats,
                    |block| fearless::kernel_x8(avx512, block),
                ));
            }
        }
    }
}

struct Row {
    backend: &'static str,
    isa: &'static str,
    voices: usize,
    lanes: usize,
    ns: f64,
    max_abs: f32,
    finite: bool,
    checksum: f64,
}

impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ROW backend={} isa={} voices={} lanes={} ns_per_voice_sample={:.4} max_abs={:.3e} finite={} checksum={:.8}",
            self.backend, self.isa, self.voices, self.lanes, self.ns, self.max_abs, self.finite, self.checksum
        )
    }
}

fn measure<const N: usize>(
    backend: &'static str,
    isa: &'static str,
    voices: usize,
    lanes: usize,
    initial: &Bank<N>,
    table: &[f32],
    reference: &[f32],
    check_only: bool,
    iters: usize,
    repeats: usize,
    mut kernel: impl FnMut(&mut Block<'_>),
) -> Row {
    let mut bank = initial.clone();
    let mut out = vec![0.0; BLOCK * N];
    with_block(&mut bank, table, &mut out, &mut kernel);
    let max_abs = max_abs_diff(reference, &out);
    let finite = out.iter().all(|sample| sample.is_finite());
    let sum = checksum(&out);
    let ns = if check_only {
        0.0
    } else {
        bench(initial, table, iters, repeats, kernel)
    };
    Row {
        backend,
        isa,
        voices,
        lanes,
        ns,
        max_abs,
        finite,
        checksum: sum,
    }
}

fn bench<const N: usize>(
    initial: &Bank<N>,
    table: &[f32],
    iters: usize,
    repeats: usize,
    mut kernel: impl FnMut(&mut Block<'_>),
) -> f64 {
    let mut bank = initial.clone();
    let mut out = vec![0.0; BLOCK * N];
    for _ in 0..20 {
        with_block(&mut bank, table, &mut out, &mut kernel);
    }
    let mut samples = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let start = Instant::now();
        for _ in 0..iters {
            with_block(&mut bank, table, &mut out, &mut kernel);
        }
        let elapsed = start.elapsed().as_secs_f64();
        samples.push(elapsed);
        black_box(&bank);
        black_box(&out);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = samples[samples.len() / 2];
    let voice_samples = (iters * BLOCK * N) as f64;
    median * 1.0e9 / voice_samples
}

fn with_block<const N: usize>(
    bank: &mut Bank<N>,
    table: &[f32],
    out: &mut [f32],
    mut kernel: impl FnMut(&mut Block<'_>),
) {
    let mut block = bank.block(table, out, BLOCK);
    kernel(&mut block);
}

fn rustc_version() -> String {
    option_env!("RUSTC_VERSION").unwrap_or("unknown").to_string()
}
