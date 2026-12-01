// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

use super::*;
use std::thread;

fn session() -> EngineLink {
    set_thread_token(CONTROL_TOKEN);
    EngineLink::new()
}

fn render(audio: &mut Audio, frames: usize) -> Vec<f32> {
    set_thread_token(AUDIO_TOKEN);
    let mut output = vec![0.0; frames];
    audio.process(&mut output);
    set_thread_token(CONTROL_TOKEN);
    output
}

fn approx(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1.0e-5, "{actual} != {expected}");
}

fn programs(events: &[DropEvent]) -> Vec<u64> {
    events
        .iter()
        .filter(|event| event.kind == DROP_PROGRAM)
        .map(|event| event.generation)
        .collect()
}

#[test]
fn halves_are_send_and_a_block_is_one_program() {
    fn assert_send<T: Send>() {}
    assert_send::<Audio>();
    assert_send::<Control>();

    let mut link = session();
    let audio = link.audio.as_mut().unwrap();
    let output = render(audio, 32);
    assert_eq!(audio.generation(), 1);
    assert!(output.iter().all(|sample| *sample == 0.0));
    assert_eq!(audio.preview_note(), None);

    let control = link.control.as_mut().unwrap();
    let telemetry = control.telemetry();
    assert_eq!(telemetry.generation, 1);
    assert_eq!(telemetry.sample_position, 32);
    assert_eq!(telemetry.playhead, 0.0);
    assert_eq!(telemetry.voice_count, 0);
    assert_eq!(telemetry.mod_len, 0);
    assert_eq!(telemetry.peak, [0.0, 0.0]);
    assert_eq!(telemetry.rms, [0.0, 0.0]);
}

#[test]
fn empty_block_publishes_telemetry_without_a_scope_sample() {
    let mut link = session();
    let audio = link.audio.as_mut().unwrap();
    let output = render(audio, 0);
    assert!(output.is_empty());
    let control = link.control.as_mut().unwrap();
    assert_eq!(control.telemetry().sample_position, 0);
    let mut scope = Vec::new();
    control.drain_scope(&mut scope);
    assert!(scope.is_empty());
}

#[test]
fn parameter_change_does_not_recompile_and_is_smoothed() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::SetMark(1.0));
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    // Two blocks of 32 consume the 64-sample fade, so the next block is pure.
    let _ = render(audio, 32);
    let _ = render(audio, 32);
    let generation = audio.generation();
    assert_eq!(generation, 2);

    let control = link.control.as_mut().unwrap();
    assert!(control.set_param(GAIN_PARAM, 0.0));
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    assert_eq!(audio.generation(), generation);
    let output = render(audio, 16);
    assert_eq!(audio.generation(), generation);

    let mut expected = 1.0f32;
    for sample in &output {
        expected += (0.0 - expected) * GAIN_COEFF;
        approx(*sample, expected);
    }
    assert!(output[0] < 1.0);
    assert!(output[15] < output[0]);
    assert!(output[15] > 0.0);
}

#[test]
fn out_of_range_parameter_is_rejected() {
    let link = session();
    let control = link.control.as_ref().unwrap();
    assert!(!control.set_param(ParamId(PARAM_COUNT as u16), 0.5));
}

#[test]
fn preview_note_does_not_recompile() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    assert!(control.preview_note(60));
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    assert_eq!(audio.preview_note(), Some(60));
    assert_eq!(audio.generation(), 1);
}

#[test]
fn swap_coalesces_to_the_newest_program_and_fades_the_old_one() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::SetMark(100.0));
    assert!(control.flush());
    control.edit(PatchEdit::SetMark(4.0));
    assert!(control.flush());

    let audio = link.audio.as_mut().unwrap();
    let output = render(audio, 32);
    // Initial mark 0 fades toward mark 4. The mark-100 program was skipped.
    assert_eq!(audio.generation(), 3);
    approx(output[0], 0.0);
    approx(output[31], 2.0);
    assert!(output.iter().all(|sample| *sample <= 4.0));

    let control = link.control.as_mut().unwrap();
    assert!(
        control.drops().is_empty(),
        "retire must not free inside process"
    );
    control.collect();
    let dropped = programs(&control.drops());
    assert_eq!(dropped, vec![2], "only the skipped program is collected");
    assert!(control
        .drops()
        .iter()
        .all(|event| event.thread == CONTROL_TOKEN));
    assert!(control
        .drops()
        .iter()
        .any(|event| event.kind == DROP_WAVETABLE && event.generation == 2));

    let audio = link.audio.as_mut().unwrap();
    let output = render(audio, 32);
    approx(output[31], 4.0);
    let control = link.control.as_mut().unwrap();
    control.collect();
    let dropped = programs(&control.drops());
    assert!(
        dropped.contains(&1),
        "fade hold ended, initial program collected"
    );
    assert!(dropped.contains(&2));
    assert!(!dropped.contains(&3));
}

#[test]
fn command_budget_leaves_later_programs_for_the_next_block() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    for mark in 0..10 {
        control.edit(PatchEdit::SetMark(mark as f32));
        assert!(control.flush());
    }
    // Generations 2..=11 are queued. One block consumes 8 of them (2..=9).
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    assert_eq!(audio.generation(), 9);

    let control = link.control.as_mut().unwrap();
    control.collect();
    let dropped = programs(&control.drops());
    assert_eq!(dropped, (2..9).collect::<Vec<_>>());

    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    assert_eq!(audio.generation(), 11);
}

#[test]
fn full_command_ring_keeps_the_latest_program_on_the_control_thread() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    for mark in 0..COMMAND_CAPACITY {
        control.edit(PatchEdit::SetMark(mark as f32));
        assert!(control.flush(), "ring should accept {mark}");
    }
    control.edit(PatchEdit::SetMark(1_000.0));
    assert!(!control.flush());
    assert!(control.has_pending_program());
    control.edit(PatchEdit::SetMark(1_001.0));
    assert!(!control.flush());
    control.collect();
    // Initial generation 1 is installed, not queued. Flushes use 2..=33.
    // Generation 34 was pending and replaced by 35, so 34 is collected here.
    let dropped = programs(&control.drops());
    assert_eq!(dropped, vec![34]);
    assert_eq!(control.drops()[0].thread, CONTROL_TOKEN);
    assert!(control.has_pending_program());
}

#[test]
fn voice_state_migrates_only_when_id_and_kind_survive() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    let osc = ModuleId(7);
    control.edit(PatchEdit::AddModule {
        id: osc,
        kind: ModuleKind::Osc,
    });
    assert!(control.flush());

    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    approx(audio.module_phase(osc).unwrap(), 2.0);
    assert_eq!(audio.generation(), 2);

    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::SetMark(1.0));
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    approx(audio.module_phase(osc).unwrap(), 4.0);
    let control = link.control.as_mut().unwrap();
    let telemetry = control.telemetry();
    approx(telemetry.playhead, 4.0);
    assert_eq!(telemetry.voice_count, VOICES as u32);
    assert_eq!(telemetry.mod_len, 1);
    assert_eq!(telemetry.mods[0].id, 7);
    approx(telemetry.mods[0].average, 4.0);
    approx(telemetry.mods[0].newest, 4.0);

    // Same id, different kind: state starts over.
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::AddModule {
        id: osc,
        kind: ModuleKind::Filter,
    });
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    approx(audio.module_phase(osc).unwrap(), 0.0);
    approx(audio.module_filter(osc).unwrap(), 2.0);

    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::RemoveModule { id: osc });
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 8);
    assert_eq!(audio.module_phase(osc), None);
    assert_eq!(link.control.as_mut().unwrap().telemetry().playhead, 0.0);
    assert_eq!(link.control.as_mut().unwrap().telemetry().voice_count, 0);
}

#[test]
fn scope_returns_block_ends_and_a_full_ring_does_not_stall() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::SetMark(1.0));
    assert!(control.flush());
    // Finish the fade so each block is a constant 1.
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 32);
    let _ = render(audio, 32);

    let mut scope = Vec::new();
    for _ in 0..3 {
        let output = render(audio, 16);
        approx(output[15], 1.0);
    }
    link.control.as_mut().unwrap().drain_scope(&mut scope);
    assert_eq!(scope.len(), 5); // two fade blocks plus three steady blocks
    approx(*scope.last().unwrap(), 1.0);

    let audio = link.audio.as_mut().unwrap();
    for _ in 0..SCOPE_CAPACITY + 5 {
        let _ = render(audio, 4);
    }
    let mut drained = Vec::new();
    link.control.as_mut().unwrap().drain_scope(&mut drained);
    assert_eq!(drained.len(), SCOPE_CAPACITY);
}

#[test]
fn steady_block_reports_peak_and_rms() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::SetMark(0.5));
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 64);
    let output = render(audio, 16);
    assert!(output.iter().all(|sample| (sample - 0.5).abs() < 1.0e-5));
    let telemetry = link.control.as_mut().unwrap().telemetry();
    approx(telemetry.peak[0], 0.5);
    approx(telemetry.peak[1], 0.5);
    approx(telemetry.rms[0], 0.5);
    approx(telemetry.rms[1], 0.5);
    assert_eq!(telemetry.sample_position, 80);
}

#[test]
fn process_is_allocation_free_while_swapping_fading_and_publishing() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::AddModule {
        id: ModuleId(1),
        kind: ModuleKind::Osc,
    });
    assert!(control.flush());
    control.edit(PatchEdit::SetMark(0.25));
    assert!(control.flush());
    assert!(control.set_param(GAIN_PARAM, 0.5));
    assert!(control.preview_note(64));

    let mut audio = link.audio.take().unwrap();
    let (audio, violations) = thread::spawn(|| {
        set_thread_token(AUDIO_TOKEN);
        let _ = assert_no_alloc::violation_count();
        assert_no_alloc::assert_no_alloc(|| {});
        assert_no_alloc::reset_violation_count();
        let mut output = vec![0.0; 32];
        let before = assert_no_alloc::violation_count();
        assert_no_alloc::assert_no_alloc(|| {
            audio.process(&mut output);
            audio.process(&mut output);
            for _ in 0..SCOPE_CAPACITY {
                audio.process(&mut output);
            }
        });
        let delta = assert_no_alloc::violation_count() - before;
        (audio, delta)
    })
    .join()
    .expect("audio thread");
    assert_eq!(violations, 0, "process allocated or freed");
    link.audio = Some(audio);

    set_thread_token(CONTROL_TOKEN);
    let control = link.control.as_mut().unwrap();
    let before = control.drops().len();
    control.collect();
    let events = control.drops();
    assert!(events.len() > before);
    assert!(events.iter().all(|event| event.thread == CONTROL_TOKEN));
    assert!(events.iter().all(|event| event.thread != AUDIO_TOKEN));
}

#[test]
fn the_allocator_guard_notices_a_real_allocation() {
    let _ = assert_no_alloc::violation_count();
    assert_no_alloc::reset_violation_count();
    assert_no_alloc::assert_no_alloc(|| {
        let _boxed = Box::new(1u64);
    });
    assert!(assert_no_alloc::violation_count() > 0);
}

#[test]
fn shutdown_reclaims_a_retired_program() {
    let mut link = session();
    let control = link.control.as_mut().unwrap();
    control.edit(PatchEdit::AddModule {
        id: ModuleId(3),
        kind: ModuleKind::Lfo,
    });
    assert!(control.flush());
    let audio = link.audio.as_mut().unwrap();
    let _ = render(audio, 128);
    // Drop runs EngineLink::shutdown. A leaked Owned fails try_cleanup.
}
