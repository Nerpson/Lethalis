// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Behaviour of the crates that were not chosen, checked the same way as the pipeline.
//!
//! A passing allocation test is not enough. `seqlock` and `left-right` take a
//! lock on the writer, which is the audio thread for telemetry.

use crate::drop_log::{DropLog, DROP_PROGRAM};
use crate::{set_thread_token, CONTROL_TOKEN};
use ringbuf::traits::{Consumer, Producer, Split};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

fn warm() {
    let _ = assert_no_alloc::violation_count();
    assert_no_alloc::assert_no_alloc(|| {});
    assert_no_alloc::reset_violation_count();
}

fn allocations_during(body: impl FnOnce()) -> u32 {
    warm();
    let before = assert_no_alloc::violation_count();
    assert_no_alloc::assert_no_alloc(body);
    assert_no_alloc::violation_count() - before
}

#[test]
fn rtrb_ringbuf_heapless_and_crossbeam_try_paths_do_not_allocate() {
    let (mut push, mut pop) = rtrb::RingBuffer::<u64>::new(8);
    assert_eq!(
        allocations_during(|| {
            push.push(1).unwrap();
            assert_eq!(pop.pop().unwrap(), 1);
        }),
        0
    );

    let ring = ringbuf::HeapRb::<u64>::new(8);
    let (mut producer, mut consumer) = ring.split();
    assert_eq!(
        allocations_during(|| {
            producer.try_push(1).unwrap();
            assert_eq!(consumer.try_pop(), Some(1));
        }),
        0
    );

    let mut queue: heapless::spsc::Queue<u64, 8> = heapless::spsc::Queue::new();
    let (mut producer, mut consumer) = queue.split();
    assert_eq!(
        allocations_during(|| {
            producer.enqueue(1).unwrap();
            assert_eq!(consumer.dequeue(), Some(1));
        }),
        0
    );

    let queue = crossbeam_queue::ArrayQueue::new(8);
    assert_eq!(
        allocations_during(|| {
            queue.push(1).unwrap();
            assert_eq!(queue.pop(), Some(1));
        }),
        0
    );

    let (sender, receiver) = crossbeam_channel::bounded::<u64>(8);
    sender.try_send(0).unwrap();
    receiver.try_recv().unwrap();
    assert_eq!(
        allocations_during(|| {
            sender.try_send(1).unwrap();
            assert_eq!(receiver.try_recv().unwrap(), 1);
        }),
        0
    );
}

#[test]
fn basedrop_and_rtgc_defer_the_destructor() {
    set_thread_token(CONTROL_TOKEN);
    let log = DropLog::new();
    let mut collector = basedrop::Collector::new();
    let handle = collector.handle();
    let owned = basedrop::Owned::new(&handle, log.probe(4, DROP_PROGRAM));
    assert_eq!(allocations_during(|| drop(owned)), 0);
    assert!(log.snapshot().is_empty());
    collector.collect();
    let events = log.snapshot();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].generation, 4);
    assert_eq!(events[0].thread, CONTROL_TOKEN);

    let log = DropLog::new();
    let mut collector = rtgc::LocalRtGc::new();
    let handle = collector.handle();
    let owned = rtgc::OwnedGc::new_loc(log.probe(9, DROP_PROGRAM), &handle);
    assert_eq!(allocations_during(|| drop(owned)), 0);
    assert!(log.snapshot().is_empty());
    collector.collect();
    let events = log.snapshot();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].generation, 9);
    assert_eq!(events[0].thread, CONTROL_TOKEN);
}

#[test]
fn arc_swap_store_of_a_fresh_arc_allocates() {
    let swap = arc_swap::ArcSwap::from(Arc::new(1u64));
    // Warm the lease table outside the guard. A later fresh store still allocates.
    std::hint::black_box(swap.load());
    let violations = allocations_during(|| {
        swap.store(Arc::new(2u64));
    });
    assert!(
        violations > 0,
        "Arc::new on the publishing thread allocated nothing"
    );
}

#[test]
fn arc_swap_load_of_an_existing_value_does_not_allocate() {
    let swap = arc_swap::ArcSwap::from(Arc::new(1u64));
    std::hint::black_box(swap.load());
    assert_eq!(
        allocations_during(|| {
            std::hint::black_box(swap.load().as_ref());
        }),
        0
    );
}

#[test]
fn simple_left_right_buffers_operations_by_allocating() {
    #[derive(Clone)]
    struct Slot(u64);
    impl simple_left_right::Absorb<u64> for Slot {
        fn absorb(&mut self, operation: u64) {
            self.0 = operation;
        }
    }

    let mut writer = simple_left_right::Writer::<Slot, u64>::new(Slot(0));
    let _reader = writer.build_reader().unwrap();
    let violations = allocations_during(|| {
        let mut guard = writer.try_lock().expect("write side is free");
        guard.apply_op(1);
    });
    assert!(violations > 0);
}

#[test]
fn seqlock_writer_blocks_while_another_writer_holds_it() {
    let lock = Arc::new(seqlock::SeqLock::new(0u64));
    let _held = lock.lock_write();
    let other = Arc::clone(&lock);
    let (started, started_rx) = mpsc::channel();
    let (finished, finished_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        started.send(()).unwrap();
        let _guard = other.lock_write();
        finished.send(()).unwrap();
    });
    started_rx.recv().unwrap();
    assert!(
        finished_rx
            .recv_timeout(Duration::from_millis(150))
            .is_err(),
        "seqlock writer did not block"
    );
    drop(_held);
    finished_rx
        .recv_timeout(Duration::from_millis(500))
        .unwrap();
    worker.join().unwrap();
}

#[test]
fn left_right_publish_blocks_while_a_reader_is_inside() {
    struct Add(i32);
    impl left_right::Absorb<Add> for i32 {
        fn absorb_first(&mut self, operation: &mut Add, _: &Self) {
            *self += operation.0;
        }
        fn absorb_second(&mut self, operation: Add, _: &Self) {
            *self += operation.0;
        }
        fn drop_first(self: Box<Self>) {}
        fn sync_with(&mut self, first: &Self) {
            *self = *first;
        }
    }

    let (mut writer, reader) = left_right::new::<i32, Add>();
    // The reader has to be inside *before* a publish snapshots epochs. A reader
    // that enters after that snapshot is treated as already on the new copy,
    // and the next publish does not wait for it.
    let guard = reader.enter().expect("read guard");
    writer.append(Add(1));
    writer.publish();

    let (finished, finished_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        writer.append(Add(1));
        writer.publish();
        finished.send(()).unwrap();
    });
    assert!(
        finished_rx
            .recv_timeout(Duration::from_millis(150))
            .is_err(),
        "left-right publish did not block on the reader"
    );
    drop(guard);
    finished_rx
        .recv_timeout(Duration::from_millis(500))
        .expect("publish did not finish after the reader left");
    worker.join().unwrap();
}
