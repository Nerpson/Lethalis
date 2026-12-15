// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Audio thread: CLAP events in, the sine engine out.
//!
//! Notes and sample-accurate gain changes are queued on a [`Host`] the
//! engine already understands. [`SineRenderer::process`] does not write a
//! sample-accurate gain back to its atomic, so when the block ends this
//! module stores that gain on the shared host base and on the atomic.
//! The voice count is the engine's [`VoiceCountSnapshot`], copied out after
//! the block.

use clack_plugin::events::spaces::CoreEventSpace;
use clack_plugin::prelude::*;
use clack_plugin::process::audio::OutputChannels;
use lethalis_engine::{SineRenderer, VoiceCountSnapshot};
use lethalis_host::{
    Gain, GainChange, Host, NoteEvent, NoteNumber, NoteOff, NoteOn, SampleOffset, Velocity,
    VoiceCount,
};

use crate::guard::catch_audio_panic;
use crate::params::{gain_from_plain, gain_id, last_gain};
use crate::shared::ShellShared;
use crate::shell::MainThread;

/// Audio-thread half of the shell.
///
/// Constructed in [`PluginAudioProcessor::activate`]. The queues are reserved
/// there, so [`process`](PluginAudioProcessor::process) does not allocate.
pub struct Processor<'a> {
    shared: &'a ShellShared,
    renderer: SineRenderer,
    voices: VoiceCountSnapshot,
    sample_rate: f32,
    interleaved: Vec<f32>,
    notes: Vec<NoteEvent>,
    changes: Vec<GainChange>,
}

impl Processor<'_> {
    /// Store `gain` on the host base and on the engine atomic.
    ///
    /// # Real-time safety
    ///
    /// Two relaxed atomic stores. Does not allocate or lock.
    pub(crate) fn commit_gain(&self, gain: Gain) {
        self.shared.set_gain(gain);
        self.renderer.set_gain_base(gain);
    }
}

impl<'a> PluginAudioProcessor<'a, ShellShared, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main: &MainThread<'a>,
        shared: &'a ShellShared,
        audio: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        let frames = usize::try_from(audio.max_frames_count).unwrap_or(1).max(1);
        let (renderer, voices) = SineRenderer::new();
        let samples = frames.saturating_mul(2);
        Ok(Self {
            shared,
            renderer,
            voices,
            sample_rate: f32_rate(audio.sample_rate),
            interleaved: vec![0.0; samples],
            notes: Vec::with_capacity(frames),
            changes: Vec::with_capacity(frames),
        })
    }

    fn process(
        &mut self,
        _process: Process<'_>,
        mut audio: Audio<'_>,
        events: Events<'_>,
    ) -> Result<ProcessStatus, PluginError> {
        let frames = block_frames(&mut audio);
        if frames == 0 || self.interleaved.len() < frames.saturating_mul(2) {
            write_silence(&mut audio)?;
            return Ok(ProcessStatus::Sleep);
        }
        self.notes.clear();
        self.changes.clear();
        let limit = u32::try_from(frames).unwrap_or(u32::MAX);
        queue_notes(events.input, limit, &mut self.notes, &mut self.changes);
        let automated = last_gain(events.input, limit);
        let Processor {
            shared,
            renderer,
            voices,
            sample_rate,
            interleaved,
            notes,
            changes,
        } = self;
        let output = &mut interleaved[..frames.saturating_mul(2)];
        catch_audio_panic(output, |output| {
            let mut host = RtHost {
                shared,
                notes,
                changes,
            };
            renderer.process(&mut host, *sample_rate, output);
            if let Some(gain) = automated {
                host.set_gain(gain);
                renderer.set_gain_base(gain);
            }
            let count = voices.latest();
            host.publish_voice_count(count);
        })?;
        write_block(&mut audio, output)?;
        let status = if shared.voice_count().get() == 0 {
            ProcessStatus::Sleep
        } else {
            ProcessStatus::Continue
        };
        Ok(status)
    }
}

fn f32_rate(sample_rate: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)]
    {
        sample_rate as f32
    }
}

fn block_frames(audio: &mut Audio<'_>) -> usize {
    audio
        .output_port(0)
        .map_or(0, |port| usize::try_from(port.frames_count()).unwrap_or(0))
}

fn queue_notes(
    input: &InputEvents,
    frame_limit: u32,
    notes: &mut Vec<NoteEvent>,
    changes: &mut Vec<GainChange>,
) {
    for event in input {
        if event.header().time() >= frame_limit {
            continue;
        }
        let time = event.header().time();
        match event.as_core_event() {
            Some(CoreEventSpace::NoteOn(note)) => {
                push_note(notes, time, note.key(), note.velocity(), true);
            }
            Some(CoreEventSpace::NoteOff(note)) => {
                push_note(notes, time, note.key(), note.velocity(), false);
            }
            Some(CoreEventSpace::ParamValue(param)) => {
                if param.param_id() != Some(gain_id()) {
                    continue;
                }
                let Some(gain) = gain_from_plain(param.value()) else {
                    continue;
                };
                push_change(changes, time, gain);
            }
            _ => {}
        }
    }
}

fn push_note(
    notes: &mut Vec<NoteEvent>,
    time: u32,
    key: clack_plugin::events::Match<u16>,
    velocity: f64,
    on: bool,
) {
    if notes.len() == notes.capacity() {
        return;
    }
    let Some(note) = midi_note(key) else {
        return;
    };
    let velocity = unit_velocity(velocity);
    let offset = SampleOffset::new(time);
    let event = if on {
        NoteEvent::On(NoteOn::new(offset, note, velocity))
    } else {
        NoteEvent::Off(NoteOff::new(offset, note, velocity))
    };
    notes.push(event);
}

fn push_change(changes: &mut Vec<GainChange>, time: u32, gain: Gain) {
    if changes.len() == changes.capacity() {
        return;
    }
    changes.push(GainChange::new(SampleOffset::new(time), gain));
}

fn midi_note(key: clack_plugin::events::Match<u16>) -> Option<NoteNumber> {
    let value = key.as_specific().copied()?;
    let byte = u8::try_from(value).ok()?;
    NoteNumber::new(byte).ok()
}

fn unit_velocity(value: f64) -> Velocity {
    #[allow(clippy::cast_possible_truncation)]
    let value = (value as f32).clamp(0.0, 1.0);
    Velocity::new(value).unwrap_or(Velocity::MIN)
}

fn write_block(audio: &mut Audio<'_>, interleaved: &[f32]) -> Result<(), PluginError> {
    let ports = audio.output_port_count();
    for index in 0..ports {
        let Some(mut port) = audio.output_port(index) else {
            continue;
        };
        match port
            .channels()
            .map_err(|_| PluginError::Message("the host passed an invalid audio buffer"))?
        {
            SampleType::F32(mut channels) => copy_f32(&mut channels, interleaved),
            SampleType::F64(mut channels) => copy_f64(&mut channels, interleaved),
            SampleType::Both(mut narrow, mut wide) => {
                copy_f32(&mut narrow, interleaved);
                copy_f64(&mut wide, interleaved);
            }
        }
    }
    Ok(())
}

fn copy_f32(channels: &mut OutputChannels<'_, f32>, interleaved: &[f32]) {
    let count = channels.channel_count();
    for channel in 0..count {
        let Some(buffer) = channels.channel_mut(channel) else {
            continue;
        };
        let source = usize::try_from(channel).unwrap_or(0) % 2;
        for (index, sample) in buffer.iter_mut().enumerate() {
            *sample = interleaved
                .get(index.saturating_mul(2).saturating_add(source))
                .copied()
                .unwrap_or(0.0);
        }
    }
}

fn copy_f64(channels: &mut OutputChannels<'_, f64>, interleaved: &[f32]) {
    let count = channels.channel_count();
    for channel in 0..count {
        let Some(buffer) = channels.channel_mut(channel) else {
            continue;
        };
        let source = usize::try_from(channel).unwrap_or(0) % 2;
        for (index, sample) in buffer.iter_mut().enumerate() {
            let value = interleaved
                .get(index.saturating_mul(2).saturating_add(source))
                .copied()
                .unwrap_or(0.0);
            *sample = f64::from(value);
        }
    }
}

fn write_silence(audio: &mut Audio<'_>) -> Result<(), PluginError> {
    let ports = audio.output_port_count();
    for index in 0..ports {
        let Some(mut port) = audio.output_port(index) else {
            continue;
        };
        match port
            .channels()
            .map_err(|_| PluginError::Message("the host passed an invalid audio buffer"))?
        {
            SampleType::F32(mut channels) => fill(&mut channels, 0.0),
            SampleType::F64(mut channels) => fill(&mut channels, 0.0),
            SampleType::Both(mut narrow, mut wide) => {
                fill(&mut narrow, 0.0);
                fill(&mut wide, 0.0);
            }
        }
    }
    Ok(())
}

fn fill<S: Copy>(channels: &mut OutputChannels<'_, S>, silence: S) {
    let count = channels.channel_count();
    for index in 0..count {
        if let Some(buffer) = channels.channel_mut(index) {
            buffer.fill(silence);
        }
    }
}

/// Audio-thread host. The event queues were reserved in `activate`.
struct RtHost<'a> {
    shared: &'a ShellShared,
    notes: &'a mut Vec<NoteEvent>,
    changes: &'a mut Vec<GainChange>,
}

impl Host for RtHost<'_> {
    fn note_on(&mut self, event: NoteOn) {
        push_capped(self.notes, NoteEvent::On(event));
    }

    fn note_off(&mut self, event: NoteOff) {
        push_capped(self.notes, NoteEvent::Off(event));
    }

    fn notes(&self) -> &[NoteEvent] {
        self.notes
    }

    fn set_gain(&mut self, gain: Gain) {
        self.shared.set_gain(gain);
    }

    fn gain(&self) -> Gain {
        self.shared.gain()
    }

    fn change_gain(&mut self, change: GainChange) {
        push_capped(self.changes, change);
    }

    fn gain_changes(&self) -> &[GainChange] {
        self.changes
    }

    fn set_state(&mut self, _bytes: &[u8]) {}

    fn state(&self) -> &[u8] {
        b""
    }

    fn publish_voice_count(&mut self, count: VoiceCount) {
        self.shared.set_voice_count(count);
    }

    fn voice_count(&self) -> VoiceCount {
        self.shared.voice_count()
    }

    fn clear_block(&mut self) {
        self.notes.clear();
        self.changes.clear();
    }
}

fn push_capped<T>(items: &mut Vec<T>, item: T) {
    if items.len() < items.capacity() {
        items.push(item);
    }
}

#[cfg(test)]
mod tests {
    use lethalis_host::{Host, NoteNumber, NoteOn, SampleOffset, Velocity};

    use super::RtHost;
    use crate::params::GAIN_DEFAULT;
    use crate::shared::ShellShared;

    #[test]
    fn a_note_publishes_the_engine_voice_snapshot() {
        let shared = ShellShared::new();
        assert_eq!(shared.plain_gain().to_bits(), GAIN_DEFAULT.to_bits());
        let (mut renderer, mut voices) = lethalis_engine::SineRenderer::new();
        let mut notes = Vec::with_capacity(4);
        let mut changes = Vec::new();
        notes.push(lethalis_host::NoteEvent::On(NoteOn::new(
            SampleOffset::new(0),
            NoteNumber::new(69).expect("A4"),
            Velocity::MAX,
        )));
        let mut output = [0.0_f32; 128];
        {
            let mut host = RtHost {
                shared: &shared,
                notes: &mut notes,
                changes: &mut changes,
            };
            renderer.process(&mut host, 48_000.0, &mut output);
            let count = voices.latest();
            host.publish_voice_count(count);
        }
        assert_eq!(shared.voice_count().get(), 1);
        assert!(output.iter().any(|sample| sample.abs() > 0.05));
    }
}
