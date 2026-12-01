// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Criterion comparison of the messaging candidates.
//!
//! Same-thread loops rank the uncontended operation. Cross-thread loops are
//! closer to a plugin: one core publishes, another consumes. Retire benches
//! time only the audio-side drop or push; freeing happens outside the timer.

use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use lethalis_messaging_spike::{EngineLink, ModuleId, ModuleKind, PatchEdit, Telemetry};
use ringbuf::traits::{Consumer, Producer, Split};
use std::hint::{black_box, spin_loop};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn tune(group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>) {
    group.sample_size(10);
    group.measurement_time(Duration::from_millis(250));
    group.warm_up_time(Duration::from_millis(50));
}

fn spsc(c: &mut Criterion) {
    let mut group = c.benchmark_group("spsc_same_thread");
    tune(&mut group);

    group.bench_function("rtrb", |b| {
        let (mut push, mut pop) = rtrb::RingBuffer::<u64>::new(1024);
        b.iter(|| {
            push.push(black_box(1u64)).unwrap();
            black_box(pop.pop().unwrap());
        });
    });
    group.bench_function("ringbuf", |b| {
        let ring = ringbuf::HeapRb::<u64>::new(1024);
        let (mut producer, mut consumer) = ring.split();
        b.iter(|| {
            producer.try_push(black_box(1u64)).unwrap();
            black_box(consumer.try_pop().unwrap());
        });
    });
    group.bench_function("array_queue", |b| {
        let queue = crossbeam_queue::ArrayQueue::new(1024);
        b.iter(|| {
            queue.push(black_box(1u64)).unwrap();
            black_box(queue.pop().unwrap());
        });
    });
    group.bench_function("heapless", |b| {
        let mut queue: heapless::spsc::Queue<u64, 1024> = heapless::spsc::Queue::new();
        let (mut producer, mut consumer) = queue.split();
        b.iter(|| {
            producer.enqueue(black_box(1u64)).unwrap();
            black_box(consumer.dequeue().unwrap());
        });
    });
    group.bench_function("crossbeam_channel", |b| {
        let (sender, receiver) = crossbeam_channel::bounded::<u64>(1024);
        b.iter(|| {
            sender.try_send(black_box(1u64)).unwrap();
            black_box(receiver.try_recv().unwrap());
        });
    });
    group.bench_function("std_mpsc", |b| {
        let (sender, receiver) = std::sync::mpsc::sync_channel::<u64>(1024);
        b.iter(|| {
            sender.try_send(black_box(1u64)).unwrap();
            black_box(receiver.try_recv().unwrap());
        });
    });
    group.finish();
}

fn spsc_cross_thread(c: &mut Criterion) {
    let mut group = c.benchmark_group("spsc_cross_thread");
    tune(&mut group);
    group.bench_function("rtrb", |b| {
        b.iter_custom(cross_rtrb);
    });
    group.bench_function("ringbuf", |b| {
        b.iter_custom(cross_ringbuf);
    });
    group.bench_function("array_queue", |b| {
        b.iter_custom(cross_array);
    });
    group.finish();
}

fn cross_rtrb(iters: u64) -> Duration {
    let capacity = (iters as usize).clamp(2, 65_536);
    let (mut push, mut pop) = rtrb::RingBuffer::<u64>::new(capacity);
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(move || {
            for index in 0..iters {
                let mut value = index;
                loop {
                    match push.push(value) {
                        Ok(()) => break,
                        Err(rtrb::PushError::Full(returned)) => {
                            value = returned;
                            spin_loop();
                        }
                    }
                }
            }
        });
        for _ in 0..iters {
            while pop.pop().is_err() {
                spin_loop();
            }
        }
    });
    start.elapsed()
}

fn cross_ringbuf(iters: u64) -> Duration {
    let capacity = (iters as usize).clamp(2, 65_536);
    let ring = ringbuf::HeapRb::<u64>::new(capacity);
    let (mut producer, mut consumer) = ring.split();
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(move || {
            for index in 0..iters {
                let mut value = index;
                loop {
                    match producer.try_push(value) {
                        Ok(()) => break,
                        Err(returned) => {
                            value = returned;
                            spin_loop();
                        }
                    }
                }
            }
        });
        for _ in 0..iters {
            while consumer.try_pop().is_none() {
                spin_loop();
            }
        }
    });
    start.elapsed()
}

fn cross_array(iters: u64) -> Duration {
    let capacity = (iters as usize).clamp(2, 65_536);
    let queue = Arc::new(crossbeam_queue::ArrayQueue::new(capacity));
    let producer = Arc::clone(&queue);
    let start = Instant::now();
    thread::scope(|scope| {
        scope.spawn(move || {
            for index in 0..iters {
                let mut value = index;
                loop {
                    match producer.push(value) {
                        Ok(()) => break,
                        Err(returned) => {
                            value = returned;
                            spin_loop();
                        }
                    }
                }
            }
        });
        for _ in 0..iters {
            while queue.pop().is_none() {
                spin_loop();
            }
        }
    });
    start.elapsed()
}

fn slices(c: &mut Criterion) {
    let mut group = c.benchmark_group("scope_128");
    tune(&mut group);
    let data = vec![0.25f32; 128];
    group.bench_function("rtrb", |b| {
        let (mut push, mut pop) = rtrb::RingBuffer::<f32>::new(4096);
        b.iter(|| {
            let chunk = push.write_chunk_uninit(data.len()).unwrap();
            chunk.fill_from_iter(&mut data.iter().copied());
            let chunk = pop.read_chunk(data.len()).unwrap();
            black_box(chunk.len());
            chunk.commit_all();
        });
    });
    group.bench_function("ringbuf", |b| {
        let ring = ringbuf::HeapRb::<f32>::new(4096);
        let (mut producer, mut consumer) = ring.split();
        let mut out = vec![0.0f32; 128];
        b.iter(|| {
            producer.push_slice(black_box(&data));
            consumer.pop_slice(&mut out);
            black_box(out[0]);
        });
    });
    group.finish();
}

fn snapshots(c: &mut Criterion) {
    let mut group = c.benchmark_group("telemetry");
    tune(&mut group);
    group.bench_function("triple_buffer_in_place", |b| {
        let (mut input, mut output) = triple_buffer::triple_buffer(&Telemetry::default());
        b.iter(|| {
            input.input_buffer_mut().sample_position =
                input.input_buffer().sample_position.wrapping_add(1);
            input.publish();
            black_box(output.read().sample_position);
        });
    });
    group.bench_function("triple_buffer_write", |b| {
        let (mut input, mut output) = triple_buffer::triple_buffer(&Telemetry::default());
        b.iter(|| {
            input.write(Telemetry {
                sample_position: black_box(1),
                ..Telemetry::default()
            });
            black_box(output.read().sample_position);
        });
    });
    group.bench_function("rtrb_snapshot", |b| {
        let (mut push, mut pop) = rtrb::RingBuffer::<Telemetry>::new(8);
        b.iter(|| {
            push.push(Telemetry {
                sample_position: black_box(1),
                ..Telemetry::default()
            })
            .unwrap();
            black_box(pop.pop().unwrap().sample_position);
        });
    });
    group.bench_function("seqlock", |b| {
        let lock = seqlock::SeqLock::new(Telemetry::default());
        b.iter(|| {
            *lock.lock_write() = Telemetry {
                sample_position: black_box(1),
                ..Telemetry::default()
            };
            black_box(lock.read().sample_position);
        });
    });
    group.bench_function("arc_swap_prebuilt", |b| {
        let first = Arc::new(Telemetry::default());
        let second = Arc::new(Telemetry {
            sample_position: 1,
            ..Telemetry::default()
        });
        let swap = arc_swap::ArcSwap::from(Arc::clone(&first));
        let mut flip = false;
        b.iter(|| {
            if flip {
                swap.store(Arc::clone(&first));
            } else {
                swap.store(Arc::clone(&second));
            }
            flip = !flip;
            black_box(swap.load().sample_position);
        });
    });
    group.finish();
}

fn retire(c: &mut Criterion) {
    let mut group = c.benchmark_group("retire");
    tune(&mut group);

    group.bench_function("basedrop_drop", |b| {
        let mut collector = basedrop::Collector::new();
        let handle = collector.handle();
        b.iter_custom(|iters| {
            let items: Vec<_> = (0..iters)
                .map(|_| basedrop::Owned::new(&handle, [0u8; 64]))
                .collect();
            let start = Instant::now();
            for item in items {
                drop(item);
            }
            let elapsed = start.elapsed();
            collector.collect();
            elapsed
        });
    });
    group.bench_function("rtgc_drop", |b| {
        let mut collector = rtgc::LocalRtGc::new();
        let handle = collector.handle();
        b.iter_custom(|iters| {
            let items: Vec<_> = (0..iters)
                .map(|_| rtgc::OwnedGc::new_loc([0u8; 64], &handle))
                .collect();
            let start = Instant::now();
            for item in items {
                drop(item);
            }
            let elapsed = start.elapsed();
            collector.collect();
            elapsed
        });
    });
    group.bench_function("rtrb_push_box", |b| {
        b.iter_custom(|iters| {
            let capacity = (iters as usize).max(1);
            let (mut push, mut pop) = rtrb::RingBuffer::<Box<[u8; 64]>>::new(capacity);
            let items: Vec<_> = (0..iters).map(|_| Box::new([0u8; 64])).collect();
            let start = Instant::now();
            for item in items {
                push.push(item).unwrap();
            }
            let elapsed = start.elapsed();
            while pop.pop().is_ok() {}
            elapsed
        });
    });
    group.bench_function("basedrop_collect_1_of_1024", |b| {
        let mut collector = basedrop::Collector::new();
        let handle = collector.handle();
        let live: Vec<_> = (0..1024)
            .map(|_| basedrop::Shared::new(&handle, 0u64))
            .collect();
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for _ in 0..iters {
                drop(basedrop::Owned::new(&handle, 1u64));
                let start = Instant::now();
                collector.collect();
                total += start.elapsed();
            }
            total
        });
        black_box(live.len());
    });
    group.bench_function("rtgc_collect_1_of_1024", |b| {
        let mut collector = rtgc::LocalRtGc::new();
        let handle = collector.handle();
        let live: Vec<_> = (0..1024)
            .map(|_| rtgc::OwnedGc::new_loc(0u64, &handle))
            .collect();
        b.iter_custom(|iters| {
            let mut total = Duration::ZERO;
            for _ in 0..iters {
                drop(rtgc::OwnedGc::new_loc(1u64, &handle));
                let start = Instant::now();
                collector.collect();
                total += start.elapsed();
            }
            total
        });
        black_box(live.len());
    });
    group.finish();
}

fn pipeline(c: &mut Criterion) {
    let mut group = c.benchmark_group("pipeline");
    tune(&mut group);
    let mut link = EngineLink::new();
    let mut audio = link.audio.take().unwrap();
    {
        let control = link.control.as_mut().unwrap();
        control.edit(PatchEdit::AddModule {
            id: ModuleId(1),
            kind: ModuleKind::Osc,
        });
        assert!(control.flush());
        let mut output = vec![0.0; 128];
        audio.process(&mut output);
        let mut mark = 0u32;
        group.bench_function("process_128_steady", |b| {
            b.iter(|| audio.process(black_box(&mut output)));
        });
        group.bench_function("process_128_one_swap", |b| {
            b.iter_batched(
                || {
                    control.collect();
                    mark = mark.wrapping_add(1);
                    control.edit(PatchEdit::SetMark(mark as f32));
                    assert!(control.flush());
                },
                |()| audio.process(&mut output),
                BatchSize::PerIteration,
            );
        });
        black_box(output[0]);
    }
    link.audio = Some(audio);
}

criterion_group!(
    benches,
    spsc,
    spsc_cross_thread,
    slices,
    snapshots,
    retire,
    pipeline
);
criterion_main!(benches);
