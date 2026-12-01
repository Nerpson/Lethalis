---
status: accepted
date: 2026-12-01
decision-makers: Nicolas 'Nerpson' Jullien
consulted:
informed:
---

# GUI, control and audio threads meet through rtrb, triple_buffer and basedrop

## Context and Problem Statement

Lethalis compiles a patch into an immutable `EngineProgram` on a control thread and swaps that program into the audio callback at a block boundary. The callback also publishes meters, playheads and modulation values for the GUI, and a scope stream. The engine architecture forbids allocation, deallocation, locks and unbounded work on the audio thread. Knobs must not recompile.

Issue #5 asks for a spike on `rtrb`, `triple_buffer` and `basedrop`, a comparison with the other crates that do the same jobs, an `assert_no_alloc` proof, and criterion numbers. The prototype is on [`spike/thread-messaging`](https://gitlab.com/Nerpson/lethalis/-/tree/spike/thread-messaging) at [`a6a0321`](https://gitlab.com/Nerpson/lethalis/-/commit/a6a0321c16edd722ebf539840ddc0a7baf045475). That branch is never merged. Nicolas accepted this decision on 2026-12-01, including the two licence formalities under [Licence](#licence).

Four transfers have different shapes:

| Transfer | Direction | Shape |
|---|---|---|
| Compiled program, note preview | Control → audio | Small queue. A newer program replaces older ones that have not rendered. |
| Parameter base | Control → audio | One float per knob. No queue, no recompile. |
| Telemetry (meters, playheads, modulation) | Audio → GUI | Latest value only. A missed frame is discarded. |
| Scope / sample stream | Audio → GUI | A stream. Dropping a hop is acceptable. |
| Retired program, wavetable, sample | Audio → control | The audio thread gives up ownership. The control thread frees. |

## Decision Drivers

- The audio callback allocates nothing, frees nothing, and takes no lock.
- A slow GUI or a full queue does not stall the callback. Publishing telemetry always succeeds.
- A program swap happens before the first sample of a block. Voice state for a module whose id and kind both survive is copied from storage that already exists.
- Destructors of retired programs and of shared assets run on the control thread.
- The licence is already on the project's dependency allow list, or this ADR names the one-line exception.
- One deferred-free mechanism covers programs, wavetables and samples.
- Reuse a crate. The callback rate is a few hundred blocks a second, so a few nanoseconds do not decide the crate.

## Considered Options

Commands and scope:

- `rtrb` 0.4.1
- `ringbuf` 0.6.0
- `heapless::spsc` 0.9.4
- `crossbeam-queue::ArrayQueue` 0.3.14
- `crossbeam-channel` 0.5.17 (bounded `try_send` / `try_recv`)
- `std::sync::mpsc::sync_channel`
- `disruptor` 4.4.0, `thingbuf` 0.1.6, `swap-buffer-queue` 0.2.1, `double-buffer` 1.0.0 (reviewed, not benchmarked)

Telemetry:

- `triple_buffer` 9.0.1
- an `rtrb` slot of the same snapshot
- `left-right` 0.11.8
- `simple-left-right` 0.2.3
- `seqlock` 0.2.0
- `arc-swap` 1.9.5
- `basedrop::SharedCell` (part of 0.1.3)

Deferred free:

- `basedrop` 0.1.3
- `rtgc` 0.4.0 (`LocalRtGc`)
- an `rtrb` ring of `Box<T>` drained on the control thread
- `audio-garbage-collector` 1.2.0, `crossbeam-epoch`, `seize` (reviewed, not benchmarked)

Parameters:

- `atomic_float` 1.1.0
- `AtomicU32` with a bit cast (no crate)

Guard:

- `assert_no_alloc` 1.1.2

## Decision Outcome

Chosen option: **`rtrb` for commands and scope, `triple_buffer` for telemetry, `basedrop` for deferred free, `atomic_float` for parameter bases, `assert_no_alloc` as the debug and test guard.**

The audio side of that set does not allocate. In the spike, `Audio::process` swaps a program, retires the previous one, clones and drops a wavetable handle, smooths parameters, publishes telemetry and pushes scope hops, including after the scope ring is full. Wrapped in `assert_no_alloc`, the violation count stays 0. The same guard counts a `Box::new` in the same callback. Destructors recorded by the spike run on the control thread, inside `Control::collect`, after the callback has returned.

`rtrb` 0.4.1 (published the same day as 0.3.6; same wait-free contract) is the command and scope ring. `ringbuf` is the same class of SPSC ring and is within about a nanosecond on the scope-sized copy. `rtrb` stays the choice because the whole crate is that ring: fixed capacity, wait-free push and pop, chunk reads and writes, no allocation after construction. `ringbuf` 0.6 also passed the allocation test. Its extra modes (static storage, exclusive overwrite) are not used here, and its cross-thread edge in the table below is about one nanosecond.

`triple_buffer` 9.0.1 is the telemetry snapshot. Both sides are bounded wait-free, the publish always succeeds, and the reader sees the latest value. An `rtrb` of the same struct is faster and has the wrong shape: a full ring refuses the new snapshot, and a queued snapshot is older than the one the audio thread just rendered. The GUI reads meters, the sample playhead, the oscillator phase and a bounded list of modulation values. The spike caps that list at 64 sources, which is the set the GUI has subscribed to (what is on screen), not every module in an unlimited patch. Stereo meters and a later CPU ratio are fields of this same snapshot.

`basedrop` 0.1.3 retires programs (`Owned`, uniquely mutable voice state) and shared assets (`Shared` for wavetables and samples). Dropping either on the audio thread is an atomic enqueue. `Node::queue_drop` does not run the destructor and does not allocate. `Control::collect` runs the destructor. With 1024 live allocations, collecting one retired object takes about 40 ns. `rtgc` does the same audio-side drop without allocating, and its collect of one object among 1024 takes about 1.1 µs because it locks a registry and scans every live allocation. Registration takes that same mutex. The default collector is process-global, which is the wrong lifetime for a plugin that can be instantiated more than once. `LocalRtGc` avoids the global and keeps the scan.

`atomic_float` 1.1.0 stores parameter bases. A store is a relaxed `AtomicU32`. The audio thread smooths every sample from those bases. A knob does not mark the patch dirty and does not compile.

`assert_no_alloc` 1.1.2 wraps `process` in tests. It is a dev-dependency only, so debug and release builds of the plugin do not link it.

### Rules for the implementation

- The control thread applies structural edits to the patch. One flush compiles at most one program and pushes `Owned<EngineProgram>`. Edits that share a frame compile once.
- The command ring holds 32 slots in the spike. The callback pops at most 8 commands. Program commands in that batch collapse to the newest; the others are retired without rendering. A note preview is a command on the same ring and does not compile.
- When the ring is full, the newest program stays pending on the control thread and the next flush retries. The callback does not wait.
- The swap runs before the first sample. Every sample of the block belongs to the program that is current at the start of the call. Voice state is copied when `ModuleId` and kind both survive. New modules keep the zeroed state from compile. A kind change starts over.
- The previous program is held for the fade (about 5 ms in the product; 64 samples in the spike) and then retired. A second swap retires the program that was already fading.
- The control thread calls `collect` once per frame. Shutdown drops the audio half first (the callback has returned), drops the rings on the control thread, collects, drops the `Handle`, and `try_cleanup`. Dropping the collector while garbage or handles remain leaks; `basedrop` documents that, and shutdown treats a failed cleanup as a bug.
- The audio thread may clone and drop `Shared` handles. The destructor still runs in `collect`.
- Scope hops use a second `rtrb`. A full ring drops the hop.
- Host automation, when it arrives later, writes the same atomics or a preallocated event list. It does not add a crate.

### Licence

Accepted by Nicolas on 2026-12-01. `deny.toml` arrives with the scaffolding MR, so this ADR does not edit it.

- **`assert_no_alloc`.** BSD-1-Clause is allowed for this crate only, and only as a dev-dependency used by tests. It must not become a normal dependency of a debug or release build.
- **`basedrop`.** The published `license` field is the non-SPDX string `MIT/Apache-2.0`. The crate ships MIT and Apache-2.0 texts. The MR that first adds the dependency writes a `cargo-deny` clarification to `MIT OR Apache-2.0`.

### Consequences

- Good, because the callback's allocation and lock behaviour is tested with `assert_no_alloc` in the test suite, and a swap adds about 30 ns on top of a 1.25 µs 128-frame render in the spike.
- Good, because programs, wavetables and samples share one collector, and a stalled control thread cannot fill a retire queue and block the next swap.
- Good, because the GUI reads a snapshot and a scope and never aliases engine memory. The engine never depends on the GUI.
- Bad, because `basedrop`'s `license` field is the non-SPDX string `MIT/Apache-2.0`. The clarification to `MIT OR Apache-2.0` is accepted and belongs in the MR that first adds the crate.
- Bad, because `basedrop` 0.1.3 (2025-10-29) is a small unsafe queue with one maintainer. `rtgc` 0.4.0 is the fallback if a leak shows up under the later stress harness: the audio drop is safe, and the cost is the slower collect.
- Bad, because `assert_no_alloc` stays out of plugin builds. BSD-1-Clause is allowed for the dev-dependency used by tests, and for nothing else.
- Bad, because `triple_buffer` is MPL-2.0. That licence is already allowed. A local modification of its files stays under MPL-2.0. The spike does not vendor it.

### Confirmation

The spike tests are the check for this decision until the engine exists:

- `process_is_allocation_free_while_swapping_fading_and_publishing` runs the callback on a dedicated thread inside `assert_no_alloc`.
- `swap_coalesces_to_the_newest_program_and_fades_the_old_one`, `command_budget_leaves_later_programs_for_the_next_block` and `voice_state_migrates_only_when_id_and_kind_survive` lock the block boundary, the coalesce rule and migration.
- `basedrop_and_rtgc_defer_the_destructor` records the thread id of the destructor.
- `left_right_publish_blocks_while_a_reader_is_inside` and `seqlock_writer_blocks_while_another_writer_holds_it` are the negative checks for "the writer takes a lock".
- `cargo bench --bench messaging` on the spike reproduces the table below. rustc 1.100.1, Linux x86_64, criterion 0.8.2, 10 samples. The rings are hot in cache. The numbers rank the crates; they are not a DAW budget.

When `lethal-engine` lands, the tests wrap `process` in `assert_no_alloc`, and the build-vs-reuse row for these crates is updated in the same MR that adds the dependencies. That MR also writes the `basedrop` clarification. This MR only adds the ADR. `deny.toml` is not part of it.

## Pros and Cons of the Options

### rtrb 0.4.1 (chosen for commands and scope)

- Good, because push and pop are wait-free, return immediately when the ring is full or empty, and do no allocation after `RingBuffer::new`. The chunk API writes a scope hop straight into the ring.
- Good, because the same-thread round trip is 1.89 ns and a 128-frame scope copy is 12.7 ns, level with `ringbuf`.
- Bad, because it has no latest-value overwrite that is safe with a concurrent reader. Telemetry does not belong here.

### ringbuf 0.6.0

- Good, because `try_push` / `try_pop` and `push_slice` do not allocate (tested) and complete without waiting. Cross-thread throughput was 4.5 ns per `u64` against `rtrb`'s 5.7 ns.
- Bad, because the crate also offers shared and exclusive modes, and concurrent overwrite takes exclusive access. The extra surface is unused. The nanosecond does not pay for a second SPSC crate.

### heapless::spsc 0.9.4

- Good, because the same-thread round trip was the fastest in the table (1.34 ns) and the storage is inline, so the queue itself never allocates.
- Bad, because the storage has to stay borrowed by both ends (`split` returns a producer and a consumer tied to the queue). The plugin already allocates the ring once on the control thread. There is no chunk API for the scope.

### crossbeam ArrayQueue, crossbeam-channel, std mpsc

- Good, because bounded `try_send` / `try_recv` and `ArrayQueue::push` did not allocate after construction in the spike.
- Bad, because they are MPMC protocols. Same-thread round trips were 12.6 ns (`ArrayQueue`), 16.9 ns (`crossbeam-channel`) and 15.6 ns (`sync_channel`). `std::sync::mpsc` takes a mutex. `ArrayQueue` cross-thread was 29 ns.

### disruptor, thingbuf, swap-buffer-queue, double-buffer

- `disruptor` 4.4.0 wants a busy-spin wait or a thread it owns. A host callback cannot spin waiting for the GUI, and the GUI does not need a core dedicated to draining commands.
- `thingbuf` recycles fixed-size slots. An `EngineProgram` grows with the patch.
- `swap-buffer-queue` is an MPSC buffer aimed at IO writes.
- `double-buffer` 1.0.0 swaps two values with no atomics. It is single-threaded. Its licence is Unlicense, which is not on the allow list.

### triple_buffer 9.0.1 (chosen for telemetry)

- Good, because publish and read are bounded wait-free, the in-place API updates meters without building a new snapshot, and a publish always succeeds. In-place publish of the spike snapshot was 15.0 ns; a full `write` was 21.2 ns.
- Bad, because the snapshot is stored three times. At 64 modulation sources that is a few kilobytes, which is the right trade for a wait-free reader and writer.
- Bad, because MPL-2.0 covers the crate's own files if we patch them.

### rtrb as a telemetry queue

- Good, because moving one snapshot through the ring was 9.3 ns, the fastest publish in the table.
- Bad, because a full ring refuses the new value, and the value the GUI pops can be older than the latest block. Meters and playheads want the latest sample.

### left-right 0.11.8 and simple-left-right 0.2.3

- Good, because a reader can run beside a writer, and `left-right::publish` is the documented way to expose a new copy.
- Bad, because `publish` waits until readers that were inside at the previous snapshot have left. The spike holds a read guard and the next `publish` does not return for 150 ms. The audio thread is the writer of telemetry, so that wait is a glitch.
- Bad, because `try_publish` still takes the epoch-slab mutex (`epochs.lock()` in 0.11.8).
- Bad, because `simple-left-right`'s `apply_op` pushes a `VecDeque` once a reader exists. The spike counts an allocation on that call. The op log is the wrong place for a full snapshot.

### seqlock 0.2.0

- Good, because a classical sequence lock lets the writer proceed while readers retry. A telemetry struct is `Copy`, so the type fits.
- Bad, because this crate's writer takes a `parking_lot` mutex. The spike holds `lock_write` on one thread and the other `lock_write` does not return for 150 ms. The last release is 2023-03-30, and the `license` field is the non-SPDX string `Apache-2.0/MIT`.

### arc-swap 1.9.5 and basedrop::SharedCell

- Good, because `ArcSwap::load` of a value that already exists did not allocate in the spike, and a control thread could publish a new `Arc` for an immutable table.
- Bad, because `Arc::new` on the publishing thread allocates. The test counts that allocation. Telemetry is published by the audio thread, every block.
- Bad, because dropping the last `Arc` frees. An audio thread that replaces its own handle would free the old snapshot unless something else still owns it.
- Bad, because in `basedrop` 0.1.3 `SharedCell::replace` spins while `readers != 0`. The program also needs mutable voice state, and a `Shared` that the cell also holds cannot be mutated. The swap stays on the `rtrb` command, with `Owned` as the unique owner.

### basedrop 0.1.3 (chosen for deferred free)

- Good, because `Owned` is uniquely mutable and `Shared` is the wavetable handle. Drop on the audio thread is an atomic swap plus a store, with no allocation. The spike's callback retires programs under `assert_no_alloc` and the destructor runs later on the control thread.
- Good, because collect does not take a lock, and collecting one object while 1024 stay live is 39.5 ns. The collector is per engine instance.
- Bad, because the `license` field is not SPDX. The MR that first adds the crate clarifies it as `MIT OR Apache-2.0`. The implementation is unsafe, and dropping the collector early leaks. Shutdown calls `try_cleanup` and fails if anything is still live.

### rtgc 0.4.0

- Good, because `OwnedGc::drop` did not allocate and the destructor ran in `LocalRtGc::collect`. The licence is MIT. The audio drop was 10.4 ns.
- Bad, because `collect` of one object among 1024 took 1.10 µs, about 27 times `basedrop`, under a mutex that registration also takes. The README's default is a process-global collector. `Owned` in `basedrop` is a single allocation; `OwnedGc` registers a second `Arc` in a boxed list.
- This is the fallback if a leak shows up, not the default. The licence clarification is accepted, so it is not a reason to switch.

### rtrb ring of Box, audio-garbage-collector, epoch collectors

- Good, because pushing a `Box` into `rtrb` was the fastest retire in the table (3.7 ns) and the control thread frees when it pops.
- Bad, because the ring is bounded. A control thread that does not drain forces the callback to keep the old program or to drop it in place. `basedrop` has no such failure.
- Bad, because a ring of boxes does not give shared ownership of a wavetable that several voices hold.
- `audio-garbage-collector` 1.2.0 wraps `basedrop` in a process-global thread and a `Mutex`. The engine already has a control thread that can call `collect`.
- `crossbeam-epoch` and `seize` defer through a thread-local bag. The bag can allocate on first pin and can drop objects on the audio thread when it flushes. That is the failure this ADR is avoiding.

### atomic_float 1.1.0 (chosen for parameters)

- Good, because load and store are relaxed atomic operations on the `f32` bits, with no allocation. The licence expression includes MIT and Apache-2.0, which the allow list already accepts.
- Bad, because a bit cast of `AtomicU32` is the same code in a few lines. The register already names this crate, and the wrapper is too small to reimplement.

### assert_no_alloc 1.1.2 (chosen as the guard)

- Good, because it is the usual detector for this problem, it sees both allocation and deallocation, and the spike's negative test shows that a `Box` in the guarded region increments the violation count.
- Good, because Nicolas allowed BSD-1-Clause for this crate on 2026-12-01, limited to a dev-dependency used by tests.
- Bad, because 1.1.2 (2021-08-03) is the current release, and the allowance stops at tests. A debug or release build of the plugin must not depend on it.

## Measurements

Point estimates from criterion (middle of the reported range), spike commit `a6a0321`, rustc 1.100.1, Linux x86_64. Same-thread tests are one push and one pop. Cross-thread tests are one `u64` with the consumer spinning. Hot cache.

| Case | Time |
|---|---|
| `heapless` SPSC, same thread | 1.34 ns |
| `rtrb` SPSC, same thread | 1.89 ns |
| `ringbuf` SPSC, same thread | 3.16 ns |
| `crossbeam` `ArrayQueue`, same thread | 12.6 ns |
| `std` `sync_channel`, same thread | 15.6 ns |
| `crossbeam-channel`, same thread | 16.9 ns |
| `ringbuf` SPSC, cross thread | 4.46 ns |
| `rtrb` SPSC, cross thread | 5.74 ns |
| `ArrayQueue`, cross thread | 29.4 ns |
| Scope, 128 `f32`, `rtrb` chunk | 12.7 ns |
| Scope, 128 `f32`, `ringbuf` slice | 13.3 ns |
| Telemetry, `rtrb` snapshot | 9.30 ns |
| Telemetry, `triple_buffer` in place | 15.0 ns |
| Telemetry, `triple_buffer` `write` | 21.2 ns |
| Telemetry, `seqlock` | 27.8 ns |
| Telemetry, `arc-swap` of a prebuilt `Arc` | 53.2 ns |
| Retire, `rtrb` push of `Box<[u8; 64]>` | 3.65 ns |
| Retire, `basedrop` `Owned::drop` | 6.63 ns |
| Retire, `rtgc` `OwnedGc::drop` | 10.4 ns |
| Collect 1 while 1024 stay live, `basedrop` | 39.5 ns |
| Collect 1 while 1024 stay live, `rtgc` | 1.10 µs |
| Spike `process`, 128 frames, steady | 1.25 µs |
| Spike `process`, 128 frames, one swap | 1.28 µs |

## More Information

- Spike (never merged): <https://gitlab.com/Nerpson/lethalis/-/tree/spike/thread-messaging>
- Commit: <https://gitlab.com/Nerpson/lethalis/-/commit/a6a0321c16edd722ebf539840ddc0a7baf045475>
- Issue: <https://gitlab.com/Nerpson/lethalis/-/work_items/5>
- `basedrop` design: <https://micahjohnston.com/posts/basedrop/>
- `rtgc` describes itself as the simpler successor and is the fallback if a leak shows up under the stress harness.

Nicolas accepted this ADR on 2026-12-01, with both licence formalities in [Licence](#licence). `deny.toml` belongs to the scaffolding MR and is not edited here. BSD-1-Clause is allowed for `assert_no_alloc` as a dev-dependency used by tests. The MR that first adds `basedrop` writes the `cargo-deny` clarification to `MIT OR Apache-2.0`.
