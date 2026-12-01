# Lethalis

Lethalis: an easy-to-use, cross-platform software synthesizer plugin (VST3, CLAP, AU, standalone) written in Rust, with unlimited modules and cable-based modulation.

## `spike/thread-messaging`

This branch is a Phase 0 spike for ADR-0006. It is not merged. The decision lives on `feature/5-adr-0006-messaging`.

`crates/messaging-spike` is a throwaway prototype of the GUI/control ↔ audio pipeline:

- structural edits compile an `EngineProgram` on the control thread
- `rtrb` carries the program and a decimated scope
- the audio thread swaps at the next block boundary and copies surviving voice state
- `basedrop` retires the old program; `Control::collect` frees it
- `atomic_float` carries knob changes, with per-sample smoothing
- `triple_buffer` publishes meters, playheads and modulation values

```sh
cargo test
cargo bench --bench messaging
```

The toolchain file pins the compiler this spike was measured with. Tests wrap `Audio::process` in `assert_no_alloc`.
