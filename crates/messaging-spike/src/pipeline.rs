// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas 'Nerpson' Jullien and the Lethalis contributors

//! Control thread and audio thread ends of the pipeline.

use crate::drop_log::{DropEvent, DropLog};
use crate::params::{ParamBank, ParamId};
use crate::program::{migrate, EngineProgram, Patch, PatchEdit};
use crate::telemetry::{ModSample, Telemetry};
use crate::{
    COMMAND_CAPACITY, FADE_SAMPLES, FILTER_STEP, GAIN_COEFF, GAIN_PARAM, MAX_COMMANDS_PER_BLOCK,
    MAX_MOD_SOURCES, PARAM_COUNT, PHASE_STEP, SCOPE_CAPACITY, VOICES,
};
use basedrop::{Collector, Handle, Owned};
use rtrb::{Producer, PushError, RingBuffer};
use std::sync::Arc;
use triple_buffer::triple_buffer;

enum Command {
    ReplaceProgram(Owned<EngineProgram>),
    PreviewNote { note: u8 },
}

struct Fading {
    program: Owned<EngineProgram>,
    left: u32,
}

/// Control-thread end. Compiles programs, writes parameters, reads telemetry.
///
/// Not real-time. It may allocate, and it is the thread that frees what the
/// audio thread retires.
pub struct Control {
    patch: Patch,
    to_audio: Producer<Command>,
    scope: rtrb::Consumer<f32>,
    telemetry: triple_buffer::Output<Telemetry>,
    params: Arc<ParamBank>,
    collector: Collector,
    handle: Handle,
    pending: Option<Owned<EngineProgram>>,
    drops: DropLog,
}

/// Audio-thread end. Owns the playing program and publishes snapshots.
pub struct Audio {
    commands: rtrb::Consumer<Command>,
    scope: Producer<f32>,
    telemetry: triple_buffer::Input<Telemetry>,
    params: Arc<ParamBank>,
    smoothed: [f32; PARAM_COUNT],
    program: Option<Owned<EngineProgram>>,
    fading: Option<Fading>,
    preview_note: Option<u8>,
    sample_position: u64,
    frames_this_block: usize,
    peak: f32,
    sum_sq: f32,
}

/// Both ends of one engine. Move [`Self::audio`] to the audio thread.
///
/// Dropping the link (with both halves in place) collects retired programs
/// and checks that basedrop has nothing left. That is the shutdown order:
/// the audio callback has already returned, then the control thread frees.
pub struct EngineLink {
    /// Control-thread half.
    pub control: Option<Control>,
    /// Audio-thread half.
    pub audio: Option<Audio>,
}

impl EngineLink {
    /// Allocates rings, the parameter table, the telemetry buffers and the
    /// initial program. The initial program is installed directly so the
    /// first callback does not wait for the ring.
    pub fn new() -> Self {
        let drops = DropLog::new();
        let collector = Collector::new();
        let handle = collector.handle();
        let params = Arc::new(ParamBank::new(PARAM_COUNT));
        let (to_audio, from_control) = RingBuffer::new(COMMAND_CAPACITY);
        let (to_scope, from_scope) = RingBuffer::new(SCOPE_CAPACITY);
        let (telemetry_in, telemetry_out) = triple_buffer(&Telemetry::default());
        let mut patch = Patch::new();
        let initial = patch.compile(&handle, &drops);
        let mut audio = Audio::new(from_control, to_scope, telemetry_in, Arc::clone(&params));
        audio.install_initial(initial);
        let control = Control {
            patch,
            to_audio,
            scope: from_scope,
            telemetry: telemetry_out,
            params,
            collector,
            handle,
            pending: None,
            drops,
        };
        Self {
            control: Some(control),
            audio: Some(audio),
        }
    }
}

impl Default for EngineLink {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for EngineLink {
    fn drop(&mut self) {
        match (self.control.take(), self.audio.take()) {
            (Some(control), Some(audio)) => control.shutdown(audio),
            (None, None) => {}
            _ => {
                if !std::thread::panicking() {
                    panic!("EngineLink dropped with only one half; move audio back before drop");
                }
            }
        }
    }
}

impl Control {
    /// Applies a structural edit. The program is built on the next [`Self::flush`].
    pub fn edit(&mut self, edit: PatchEdit) {
        self.patch.apply(edit);
    }

    /// Compiles at most one program and tries to queue it.
    ///
    /// Several edits followed by one flush compile once: intermediate graphs
    /// never enter the ring. Returns `false` when the ring is full; the
    /// program stays pending and a later flush retries. A newer edit replaces
    /// that pending program.
    ///
    /// # Real-time safety
    ///
    /// Not real-time. Compiling allocates. The push itself does not.
    #[must_use]
    pub fn flush(&mut self) -> bool {
        if self.patch.is_dirty() {
            let program = self.patch.compile(&self.handle, &self.drops);
            self.patch.clear_dirty();
            if let Some(old) = self.pending.replace(program) {
                drop(old);
            }
        }
        let Some(program) = self.pending.take() else {
            return true;
        };
        match self.to_audio.push(Command::ReplaceProgram(program)) {
            Ok(()) => true,
            Err(PushError::Full(Command::ReplaceProgram(program))) => {
                self.pending = Some(program);
                false
            }
            Err(PushError::Full(Command::PreviewNote { .. })) => false,
        }
    }

    /// Queues a note preview. Returns `false` when the command ring is full.
    ///
    /// The note is not a structural edit and does not compile a program.
    #[must_use]
    pub fn preview_note(&mut self, note: u8) -> bool {
        self.to_audio.push(Command::PreviewNote { note }).is_ok()
    }

    /// Writes a parameter base. Does not mark the patch dirty.
    ///
    /// # Real-time safety
    ///
    /// Relaxed atomic store. No allocation and no lock.
    #[must_use]
    pub fn set_param(&self, id: ParamId, value: f32) -> bool {
        self.params.store(id, value)
    }

    /// Copies the latest telemetry snapshot.
    pub fn telemetry(&mut self) -> Telemetry {
        *self.telemetry.read()
    }

    /// Moves queued scope samples into `dst`. Allocates only to grow `dst`.
    pub fn drain_scope(&mut self, dst: &mut Vec<f32>) {
        while let Ok(sample) = self.scope.pop() {
            dst.push(sample);
        }
    }

    /// Frees programs the audio thread has retired.
    ///
    /// Call this once per control-thread frame, never from the audio callback.
    /// Destructors of retired programs and their wavetables run here.
    pub fn collect(&mut self) {
        // A program drop can queue its wavetable. Collect until that settles.
        for _ in 0..4 {
            let before = self.collector.alloc_count();
            self.collector.collect();
            if self.collector.alloc_count() == before {
                break;
            }
        }
    }

    /// True when a compiled program is waiting because the command ring was full.
    pub fn has_pending_program(&self) -> bool {
        self.pending.is_some()
    }

    /// Destructors observed so far. Spike instrumentation, not a product API.
    pub fn drops(&self) -> Vec<DropEvent> {
        self.drops.snapshot()
    }

    /// Drops `audio`, frees everything it retired, and checks the collector is empty.
    ///
    /// # Real-time safety
    ///
    /// Not real-time. `audio` must not be inside [`Audio::process`].
    pub fn shutdown(self, audio: Audio) {
        drop(audio);
        let Control {
            mut collector,
            handle,
            to_audio,
            scope,
            pending,
            ..
        } = self;
        drop(to_audio);
        drop(scope);
        drop(pending);
        drop(handle);
        for _ in 0..4 {
            collector.collect();
        }
        if let Err(collector) = collector.try_cleanup() {
            panic!(
                "basedrop cleanup failed: allocs={}, handles={}",
                collector.alloc_count(),
                collector.handle_count()
            );
        }
    }
}

impl Audio {
    fn new(
        commands: rtrb::Consumer<Command>,
        scope: Producer<f32>,
        telemetry: triple_buffer::Input<Telemetry>,
        params: Arc<ParamBank>,
    ) -> Self {
        Self {
            commands,
            scope,
            telemetry,
            params,
            smoothed: [1.0; PARAM_COUNT],
            program: None,
            fading: None,
            preview_note: None,
            sample_position: 0,
            frames_this_block: 0,
            peak: 0.0,
            sum_sq: 0.0,
        }
    }

    fn install_initial(&mut self, program: Owned<EngineProgram>) {
        self.program = Some(program);
    }

    /// Generation of the program that is current for this callback.
    pub fn generation(&self) -> u64 {
        self.program
            .as_ref()
            .map(|program| program.generation)
            .unwrap_or(0)
    }

    /// Last note preview applied at a block boundary.
    pub fn preview_note(&self) -> Option<u8> {
        self.preview_note
    }

    /// Smoothed parameter, after the last [`Self::process`].
    pub fn smoothed(&self, id: ParamId) -> Option<f32> {
        self.smoothed.get(id.0 as usize).copied()
    }

    /// Voice-0 phase for `id`, if that module is in the current program.
    pub fn module_phase(&self, id: crate::ModuleId) -> Option<f32> {
        let program = self.program.as_ref()?;
        let node = program.nodes.iter().find(|node| node.id == id)?;
        Some(program.voices[node.state_index as usize].phase)
    }

    /// Voice-0 filter memory for `id`, if that module is in the current program.
    pub fn module_filter(&self, id: crate::ModuleId) -> Option<f32> {
        let program = self.program.as_ref()?;
        let node = program.nodes.iter().find(|node| node.id == id)?;
        Some(program.voices[node.state_index as usize].filter_mem)
    }

    /// Renders one block.
    ///
    /// The swap, if a program is waiting, happens before the first sample.
    /// Samples of this block all belong to the program that is current when
    /// the block starts; a program queued during the block waits for the next
    /// call. Removed material fades for [`FADE_SAMPLES`] and is then retired.
    ///
    /// # Real-time safety
    ///
    /// No allocation, no free, no lock, no unbounded loop. At most
    /// [`MAX_COMMANDS_PER_BLOCK`] commands are popped. Retiring a program
    /// enqueues it for [`Control::collect`]. A full scope ring drops one
    /// `f32`. Parameter reads are relaxed atomics. Cloning the wavetable
    /// handle only adjusts a refcount; the last handle is dropped with the
    /// program, on the control thread.
    pub fn process(&mut self, output: &mut [f32]) {
        let frames = output.len();
        self.frames_this_block = frames;
        self.consume_commands();
        self.peak = 0.0;
        self.sum_sq = 0.0;
        if frames > 0 {
            self.render(output);
            self.tick_fade(frames);
            self.publish_scope(output);
        }
        self.sample_position += frames as u64;
        self.publish_telemetry();
    }

    fn consume_commands(&mut self) {
        let mut incoming: Option<Owned<EngineProgram>> = None;
        for _ in 0..MAX_COMMANDS_PER_BLOCK {
            match self.commands.pop() {
                Ok(Command::ReplaceProgram(program)) => {
                    if let Some(skipped) = incoming.replace(program) {
                        // Never rendered. Queue it for the control thread.
                        drop(skipped);
                    }
                }
                Ok(Command::PreviewNote { note }) => self.preview_note = Some(note),
                Err(_) => break,
            }
        }
        let Some(mut new_program) = incoming else {
            return;
        };
        if let Some(old) = self.program.take() {
            migrate(&mut new_program, &old);
            if let Some(previous) = self.fading.replace(Fading {
                program: old,
                left: FADE_SAMPLES,
            }) {
                drop(previous.program);
            }
        }
        self.program = Some(new_program);
    }

    fn render(&mut self, output: &mut [f32]) {
        let frames = output.len();
        let new_mark = self
            .program
            .as_ref()
            .map(|program| program.mark)
            .unwrap_or(0.0);
        // Hold a shared wavetable handle for the block, then drop it. The
        // refcount returns to one; the allocation stays with the program.
        let table_sample = if let Some(program) = self.program.as_ref() {
            let table = program.wavetable.clone();
            let sample = table.samples[0];
            drop(table);
            sample
        } else {
            0.0
        };
        std::hint::black_box(table_sample);

        let (old_mark, fade_left) = match self.fading.as_ref() {
            Some(fading) => (fading.program.mark, fading.left),
            None => (new_mark, 0),
        };
        let (start_gain, end_gain) = if fade_left == 0 {
            (0.0, 0.0)
        } else {
            let start = fade_left as f32 / FADE_SAMPLES as f32;
            let end_left = fade_left.saturating_sub(frames as u32);
            (start, end_left as f32 / FADE_SAMPLES as f32)
        };

        for (index, slot) in output.iter_mut().enumerate() {
            self.smooth_params();
            let t = if frames == 1 {
                1.0
            } else {
                index as f32 / (frames - 1) as f32
            };
            let old_gain = start_gain + (end_gain - start_gain) * t;
            let mark = old_mark * old_gain + new_mark * (1.0 - old_gain);
            let sample = mark * self.smoothed[GAIN_PARAM.0 as usize];
            *slot = sample;
            self.peak = self.peak.max(sample.abs());
            self.sum_sq += sample * sample;
            self.advance_voices();
        }
    }

    fn smooth_params(&mut self) {
        for index in 0..PARAM_COUNT {
            let target = self.params.load(ParamId(index as u16));
            let state = &mut self.smoothed[index];
            *state += (target - *state) * GAIN_COEFF;
        }
    }

    fn advance_voices(&mut self) {
        let Some(program) = self.program.as_mut() else {
            return;
        };
        let count = program.nodes.len();
        for index in 0..count {
            let kind = program.nodes[index].kind;
            let base = program.nodes[index].state_index as usize;
            for voice in 0..VOICES {
                let slot = &mut program.voices[base + voice];
                match kind {
                    crate::ModuleKind::Filter => slot.filter_mem += FILTER_STEP,
                    crate::ModuleKind::Osc | crate::ModuleKind::Env | crate::ModuleKind::Lfo => {
                        slot.phase += PHASE_STEP
                    }
                }
            }
        }
    }

    fn tick_fade(&mut self, frames: usize) {
        let finished = match self.fading.as_mut() {
            Some(fading) => {
                fading.left = fading.left.saturating_sub(frames as u32);
                fading.left == 0
            }
            None => false,
        };
        if finished {
            if let Some(fading) = self.fading.take() {
                drop(fading.program);
            }
        }
    }

    fn publish_scope(&mut self, output: &[f32]) {
        if let Some(&sample) = output.last() {
            // Full ring: drop this hop. The scope is lossy; the callback is not.
            let _ = self.scope.push(sample);
        }
    }

    fn publish_telemetry(&mut self) {
        let mut mods = [ModSample::default(); MAX_MOD_SOURCES];
        let mut mod_len = 0u32;
        let mut playhead = 0.0;
        let mut voice_count = 0u32;
        let mut saw_osc = false;
        let generation = if let Some(program) = self.program.as_ref() {
            for node in program.nodes.iter() {
                if mod_len as usize >= MAX_MOD_SOURCES {
                    break;
                }
                let base = node.state_index as usize;
                let (average, newest) = match node.kind {
                    crate::ModuleKind::Filter => (
                        program.voices[base].filter_mem,
                        program.voices[base + VOICES - 1].filter_mem,
                    ),
                    _ => (
                        program.voices[base].phase,
                        program.voices[base + VOICES - 1].phase,
                    ),
                };
                if node.kind == crate::ModuleKind::Osc && !saw_osc {
                    playhead = average;
                    voice_count = VOICES as u32;
                    saw_osc = true;
                }
                mods[mod_len as usize] = ModSample {
                    id: node.id.0,
                    average,
                    newest,
                };
                mod_len += 1;
            }
            program.generation
        } else {
            0
        };

        let frames = self.frames_this_block;
        let rms = if frames == 0 {
            0.0
        } else {
            (self.sum_sq / frames as f32).sqrt()
        };
        let peak = self.peak;
        let position = self.sample_position;
        {
            let dst = self.telemetry.input_buffer_mut();
            *dst = Telemetry {
                generation,
                sample_position: position,
                playhead,
                peak: [peak, peak],
                rms: [rms, rms],
                voice_count,
                mod_len,
                mods,
            };
        }
        self.telemetry.publish();
    }
}
