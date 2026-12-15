// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The skeleton editor: one knob, the voice meter, and one cable.
//!
//! Update only changes the gain or the voice count. Drawing is separate.
//! A zero or negative parent does not produce a surface. Wakes faster than
//! 60 Hz do not draw.

use std::time::{Duration, Instant};

use lethalis_host::{Gain, VoiceCount};
use lethalis_widgets::{
    Frame, FrameError, FrameSize, LogicalPoint, LogicalRect, Skeleton, VoiceMeter, draw_skeleton,
};

/// Logical width of the skeleton, in pixels.
pub const WIDTH: f32 = 360.0;

/// Logical height of the skeleton, in pixels.
pub const HEIGHT: f32 = 200.0;

/// Voice-meter capacity in the skeleton.
pub const VOICE_CAPACITY: u32 = 8;

/// How often the editor may draw.
const FRAME_HZ: u16 = 60;

/// A wake this much sooner than `1 / FRAME_HZ` is still a 60 Hz tick.
///
/// The spike pacer used the same factor so a timer that fires a millisecond
/// early is not dropped. Five milliseconds is still too soon.
const FRAME_DUTY: f64 = 0.85;

/// Left and right inset of the dummy ports.
const PORT_INSET: f32 = 24.0;

/// Logical Y of the cable. The headless probe samples around this row.
const CABLE_Y: f32 = 36.0;

/// Downward sag of the skeleton cable, in logical pixels.
const CABLE_SAG: f32 = 12.0;

/// Side of the square knob, centred in the frame.
const KNOB_SIZE: f32 = 96.0;

/// Meter rectangle along the bottom. The probe samples inside it.
const METER_X: f32 = 16.0;
const METER_Y: f32 = 168.0;
const METER_HEIGHT: f32 = 20.0;

/// An editor wake that arrives sooner than this is dropped.
fn min_frame_gap() -> Duration {
    Duration::from_secs_f64(FRAME_DUTY / f64::from(FRAME_HZ))
}

/// What the skeleton can be told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Message {
    /// The knob settled on this normalised gain, in `0..=1`.
    Knob(f32),
    /// How many voices are sounding.
    Telemetry(VoiceCount),
}

/// The skeleton editor.
///
/// It names the widgets, the patch crate, and the host boundary. It does
/// not name the engine or a plugin format.
#[derive(Clone, Debug)]
pub struct Editor {
    gain: Gain,
    voices: VoiceCount,
}

impl Editor {
    /// A silent editor with no voices sounding.
    #[must_use]
    pub fn new() -> Self {
        Self {
            gain: Gain::SILENT,
            voices: VoiceCount::NONE,
        }
    }

    /// The gain the knob message last produced.
    pub const fn gain(&self) -> Gain {
        self.gain
    }

    /// The voice count the telemetry message last produced.
    pub const fn voices(&self) -> VoiceCount {
        self.voices
    }

    /// Voices shown on the meter, clamped to [`VOICE_CAPACITY`].
    ///
    /// The stored [`VoiceCount`] is not clamped. A host may publish more
    /// voices than the skeleton meter has slots; the bar stops at the capacity.
    #[must_use]
    pub const fn meter_count(&self) -> u32 {
        let count = self.voices.get();
        if count > VOICE_CAPACITY {
            VOICE_CAPACITY
        } else {
            count
        }
    }

    /// Apply `message`.
    ///
    /// A [`Message::Knob`] becomes the gain. Values outside `0..=1` are
    /// clamped, and a non-finite value is ignored. A [`Message::Telemetry`]
    /// becomes the voice count. Nothing is drawn and nothing is sent.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_gui::{Editor, Message};
    /// use lethalis_host::{Gain, VoiceCount};
    ///
    /// let mut editor = Editor::new();
    /// editor.update(Message::Knob(0.42));
    /// editor.update(Message::Telemetry(VoiceCount::new(3)));
    /// assert_eq!(editor.gain().get(), 0.42);
    /// assert_eq!(editor.voices().get(), 3);
    /// assert_eq!(editor.meter_count(), 3);
    ///
    /// editor.update(Message::Knob(f32::NAN));
    /// assert_eq!(editor.gain(), Gain::new(0.42).expect("gain"));
    /// ```
    pub fn update(&mut self, message: Message) {
        match message {
            Message::Knob(value) => {
                let value = value.clamp(0.0, 1.0);
                if let Ok(gain) = Gain::new(value) {
                    self.gain = gain;
                }
            }
            Message::Telemetry(voices) => self.voices = voices,
        }
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

/// Physical surface for a parent of `width` by `height` logical pixels
/// at `scale`.
///
/// Physical size is `round(logical × scale)`. A zero or negative parent
/// yields no surface, and so does a scale that is not positive. The check
/// does not create a device.
///
/// # Examples
///
/// ```
/// use lethalis_gui::{HEIGHT, WIDTH, surface};
/// use lethalis_widgets::FrameSize;
///
/// assert_eq!(
///     surface(WIDTH, HEIGHT, 1.5),
///     Some(FrameSize { width: 540, height: 300 })
/// );
/// assert_eq!(surface(0.0, HEIGHT, 1.0), None);
/// assert_eq!(surface(-10.0, HEIGHT, 2.0), None);
/// ```
pub fn surface(width: f32, height: f32, scale: f32) -> Option<FrameSize> {
    Some(FrameSize {
        width: physical_px(width, scale)?,
        height: physical_px(height, scale)?,
    })
}

fn physical_px(logical: f32, scale: f32) -> Option<u32> {
    if !logical.is_finite() || !scale.is_finite() || logical <= 0.0 || scale <= 0.0 {
        return None;
    }
    let value = (logical * scale).round();
    // Integers up to 2^24 are exact in `f32`. A larger surface is not one
    // this editor can name.
    if !value.is_finite() || value < 1.0 || value > 16_777_216.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(value as u32)
}

/// Drops editor wakes that arrive faster than 60 Hz.
#[derive(Clone, Debug, Default)]
pub struct FramePacer {
    last: Option<Instant>,
}

impl FramePacer {
    /// A pacer that has not yet drawn.
    #[must_use]
    pub fn new() -> Self {
        Self { last: None }
    }

    /// Whether this wake should draw.
    ///
    /// The first wake draws. A later wake draws when at least 85% of a 60 Hz
    /// period has passed since the last accepted one, about 14 ms. A rejected
    /// wake does not move the clock. This does not open a surface.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::{Duration, Instant};
    ///
    /// use lethalis_gui::FramePacer;
    ///
    /// let mut pacer = FramePacer::new();
    /// let start = Instant::now();
    /// assert!(pacer.should_draw(start));
    /// assert!(!pacer.should_draw(start + Duration::from_millis(5)));
    /// assert!(pacer.should_draw(start + Duration::from_millis(16)));
    /// ```
    pub fn should_draw(&mut self, now: Instant) -> bool {
        if let Some(last) = self.last
            && now.saturating_duration_since(last) < min_frame_gap()
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// Draw the skeleton, or nothing when the parent has no surface.
///
/// The knob rests on the gain. The meter is [`VoiceMeter::new`] with
/// [`VOICE_CAPACITY`]. The cable runs between two dummy ports near the top
/// of the frame and fades around a cursor on the knob. A zero or negative
/// parent returns `Ok(None)` before any device is created.
///
/// Drawing is not the audio thread. It allocates and waits on the GPU.
///
/// # Errors
///
/// Returns the errors from [`lethalis_widgets::draw_skeleton`] when the
/// parent does have a surface. On macOS that includes
/// [`FrameError::NoSoftwareAdapter`].
pub fn draw(
    editor: &Editor,
    parent_width: f32,
    parent_height: f32,
    scale: f32,
) -> Result<Option<Frame>, FrameError> {
    let Some(size) = surface(parent_width, parent_height, scale) else {
        return Ok(None);
    };
    let meter = VoiceMeter::new(editor.voices().get(), VOICE_CAPACITY).expect("capacity is 8");
    let scene = Skeleton {
        knob: editor.gain().get(),
        voices: meter.count(),
        capacity: meter.capacity(),
        knob_bounds: LogicalRect::new(
            (parent_width - KNOB_SIZE) * 0.5,
            (parent_height - KNOB_SIZE) * 0.5,
            KNOB_SIZE,
            KNOB_SIZE,
        ),
        meter_bounds: LogicalRect::new(
            METER_X,
            METER_Y,
            parent_width - METER_X * 2.0,
            METER_HEIGHT,
        ),
        cable_from: LogicalPoint::new(PORT_INSET, CABLE_Y),
        cable_to: LogicalPoint::new(parent_width - PORT_INSET, CABLE_Y),
        sag: CABLE_SAG,
        cursor: LogicalPoint::new(parent_width * 0.5, parent_height * 0.5),
    };
    draw_skeleton(size, scale, &scene).map(Some)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use lethalis_host::{Gain, VoiceCount};
    use lethalis_widgets::{Frame, FrameError, FrameSize};

    use super::{Editor, FramePacer, HEIGHT, Message, VOICE_CAPACITY, WIDTH, draw, surface};

    #[test]
    fn a_knob_message_produces_the_gain_and_telemetry_produces_the_count() {
        let mut editor = Editor::new();
        assert_eq!(editor.gain(), Gain::SILENT);
        assert_eq!(editor.voices(), VoiceCount::NONE);

        editor.update(Message::Knob(0.42));
        assert_eq!(editor.gain().get(), 0.42);
        assert_eq!(editor.voices(), VoiceCount::NONE);

        editor.update(Message::Telemetry(VoiceCount::new(3)));
        assert_eq!(editor.voices().get(), 3);
        assert_eq!(editor.gain().get(), 0.42);
        assert_eq!(editor.meter_count(), 3);
        assert_eq!(VOICE_CAPACITY, 8);

        editor.update(Message::Knob(1.5));
        assert_eq!(editor.gain(), Gain::UNITY);
        editor.update(Message::Knob(f32::NAN));
        assert_eq!(editor.gain(), Gain::UNITY);
        editor.update(Message::Knob(-0.2));
        assert_eq!(editor.gain(), Gain::SILENT);

        editor.update(Message::Telemetry(VoiceCount::new(12)));
        assert_eq!(editor.voices().get(), 12);
        assert_eq!(editor.meter_count(), VOICE_CAPACITY);
    }

    #[test]
    fn a_non_positive_parent_draws_no_surface() {
        let editor = Editor::new();
        assert!(matches!(draw(&editor, 0.0, HEIGHT, 1.0), Ok(None)));
        assert!(matches!(draw(&editor, WIDTH, -4.0, 1.5), Ok(None)));
        assert!(matches!(draw(&editor, WIDTH, HEIGHT, 0.0), Ok(None)));
        assert!(matches!(draw(&editor, f32::NAN, HEIGHT, 1.0), Ok(None)));
    }

    #[test]
    fn scales_are_covered_and_a_non_positive_parent_has_no_surface() {
        assert_eq!(
            surface(WIDTH, HEIGHT, 1.0),
            Some(FrameSize {
                width: 360,
                height: 200
            })
        );
        assert_eq!(
            surface(WIDTH, HEIGHT, 1.5),
            Some(FrameSize {
                width: 540,
                height: 300
            })
        );
        assert_eq!(
            surface(WIDTH, HEIGHT, 2.0),
            Some(FrameSize {
                width: 720,
                height: 400
            })
        );
        assert_eq!(surface(0.0, HEIGHT, 1.0), None);
        assert_eq!(surface(WIDTH, 0.0, 1.0), None);
        assert_eq!(surface(-10.0, HEIGHT, 1.5), None);
        assert_eq!(surface(WIDTH, -4.0, 2.0), None);
        assert_eq!(surface(0.0, 0.0, 1.0), None);
    }

    #[test]
    fn wakes_faster_than_60_hz_do_not_draw() {
        let mut pacer = FramePacer::new();
        let start = Instant::now();
        assert!(pacer.should_draw(start));
        assert!(
            !pacer.should_draw(start + Duration::from_millis(5)),
            "a 5 ms wake is faster than 60 Hz"
        );
        assert!(pacer.should_draw(start + Duration::from_millis(16)));
    }

    #[test]
    fn a_headless_frame_contains_the_knob_the_meter_and_one_cable() {
        let mut quiet = Editor::new();
        quiet.update(Message::Knob(0.0));
        let mut full = Editor::new();
        full.update(Message::Knob(1.0));
        full.update(Message::Telemetry(VoiceCount::new(VOICE_CAPACITY)));

        for scale in [1.0_f32, 1.5, 2.0] {
            let (Some(low), Some(high)) = (drawn(&quiet, scale), drawn(&full, scale)) else {
                return;
            };
            let size = surface(WIDTH, HEIGHT, scale).expect("surface");
            assert_eq!(low.width, size.width, "scale {scale}");
            assert_eq!(low.height, size.height, "scale {scale}");
            assert_eq!(high.width, size.width, "scale {scale}");
            assert!(
                frames_differ(&low, &high),
                "scale {scale}: knob 0 and knob 1 with a full meter painted the same frame"
            );
            assert!(
                cable_is_visible(&low, scale),
                "scale {scale}: the cable is missing"
            );
            assert!(
                meter_is_visible(&high, scale),
                "scale {scale}: the voice meter is missing"
            );
            assert!(
                !meter_is_visible(&low, scale),
                "scale {scale}: a count of zero still painted the meter"
            );
        }
    }

    fn drawn(editor: &Editor, scale: f32) -> Option<Frame> {
        match draw(editor, WIDTH, HEIGHT, scale) {
            Ok(Some(frame)) => Some(frame),
            Ok(None) => panic!("scale {scale} produced no surface"),
            Err(FrameError::NoSoftwareAdapter { .. }) if cfg!(target_os = "macos") => None,
            Err(error) => panic!("scale {scale}: {error}"),
        }
    }

    fn frames_differ(left: &Frame, right: &Frame) -> bool {
        left.pixels != right.pixels
    }

    fn cable_is_visible(frame: &Frame, scale: f32) -> bool {
        let x = px(180.0 * scale);
        let clear = [16, 18, 24];
        for step in 0_u16..24 {
            let y = px((28.0 + f32::from(step)) * scale);
            if let Some(pixel) = frame.pixel(x, y)
                && (pixel[0] != clear[0] || pixel[1] != clear[1] || pixel[2] != clear[2])
            {
                return true;
            }
        }
        false
    }

    fn meter_is_visible(frame: &Frame, scale: f32) -> bool {
        let x = px(40.0 * scale);
        let y = px(178.0 * scale);
        let clear = [16, 18, 24];
        frame.pixel(x, y).is_some_and(|pixel| {
            pixel[0] != clear[0] || pixel[1] != clear[1] || pixel[2] != clear[2]
        })
    }

    fn px(value: f32) -> u32 {
        let rounded = value.round();
        if !rounded.is_finite() || rounded <= 0.0 {
            return 0;
        }
        if rounded >= f32::from(u16::MAX) {
            return u32::from(u16::MAX);
        }
        // `rounded` is in `1.0..=65534.0`, which fits in `u32`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            rounded as u32
        }
    }
}
