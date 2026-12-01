# SIMD spike (never merged)

Throwaway comparison for [ADR-0007](https://gitlab.com/Nerpson/lethalis/-/blob/feature/6-adr-0007-simd/docs/adr/0007-simd.md) / GitLab `#6`. This branch is `spike/simd`. Do not merge it.

The kernel is 8 or 16 voices of a 2048-point wavetable oscillator (cubic Hermite inside a frame, linear crossfade between two frames) plus a state-variable lowpass with per-sample coefficients. One voice is one lane. Table gathers are scalar lane loads on every backend: NEON has no gather, and hardware gather is the slow path on Zen 3, which is one of the reference machines.

## Reproduce

Stable toolchain in `rust-toolchain.toml` (1.100.1 when this was measured).

```sh
cd simd-spike
cargo build --release
taskset -c 0 ./target/release/spike          # correctness and timings
./target/release/spike --check               # correctness only
```

aarch64, then qemu-user (timings from qemu are not a CPU budget):

```sh
cargo build --release --target aarch64-unknown-linux-gnu
qemu-aarch64 -L /usr/aarch64-linux-gnu \
  target/aarch64-unknown-linux-gnu/release/spike --check
```

arm64ec typecheck (no MSVC linker on this host, so this does not link):

```sh
cargo check --release --target arm64ec-pc-windows-msvc
```

`simdeez` 3.0.1 does not typecheck for `arm64ec` (`engines::neon` is referenced from code that is compiled for every architecture, while the NEON module exists only for `aarch64`). The dependency is omitted on that target so the other crates can be checked. See `results/arm64ec.txt`.

Nightly `std::simd` reference (not a candidate):

```sh
cargo +nightly build --release --features nightly-simd
```

## What was measured

- Host: KVM guest, Intel Xeon, CPUID family 6 model 207, 4 vCPUs, AVX-512 advertised. Not the Ryzen 5 5600 or 12th-gen reference machines. 1 December 2026, 18:01 CET.
- `rustc` 1.100.1. Nightly reference: 1.102.0-nightly (2026-11-30).
- Block: 128 samples. Median of 7 runs of 2000 iterations, pinned to one core.
- Logs: `results/x86-64-bench.txt`, `results/qemu-aarch64-check.txt`, `results/nightly-stdsimd.txt`.
