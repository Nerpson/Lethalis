// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! A meter for how many voices are sounding.
//!
//! The editor passes the sounding count and the capacity together. The
//! capacity is eight in the skeleton and can grow without a change here.
//! The lit bar is drawn into the headless iced frame. This meter is not a
//! level meter or a CPU meter.

use crate::frame::{ClearColour, Frame, FrameError, FrameSize, draw_scene};

/// sRGB colour of the lit portion of the meter.
///
/// A count of zero does not paint this colour. The clear colour of the
/// frame stays visible beside and, at zero, instead of the bar.
pub const VOICE_METER_COLOUR: ClearColour = ClearColour::rgba(0.93, 0.62, 0.18, 1.0);

/// How many voices are sounding, drawn against a caller-supplied capacity.
///
/// A count greater than the capacity is clamped to that capacity, so the
/// bar is full and [`VoiceMeter::count`] is the capacity. A capacity of
/// zero is refused, because the bar would have no width to divide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceMeter {
    count: u32,
    capacity: u32,
}

impl VoiceMeter {
    /// A meter showing `count` voices out of `capacity`.
    ///
    /// `count` above `capacity` is clamped to `capacity`. The skeleton
    /// editor passes a capacity of eight.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_widgets::VoiceMeter;
    ///
    /// let meter = VoiceMeter::new(3, 8).expect("capacity");
    /// assert_eq!(meter.count(), 3);
    /// assert_eq!(meter.capacity(), 8);
    /// assert_eq!(VoiceMeter::new(12, 8).expect("capacity").count(), 8);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns [`VoiceMeterError::EmptyCapacity`] when `capacity` is zero.
    pub const fn new(count: u32, capacity: u32) -> Result<Self, VoiceMeterError> {
        if capacity == 0 {
            return Err(VoiceMeterError::EmptyCapacity);
        }
        let count = if count > capacity { capacity } else { count };
        Ok(Self { count, capacity })
    }

    /// Voices shown on the bar, after clamping to [`Self::capacity`].
    #[must_use]
    pub const fn count(self) -> u32 {
        self.count
    }

    /// How many voices the bar is divided into.
    #[must_use]
    pub const fn capacity(self) -> u32 {
        self.capacity
    }

    /// Draw the meter on wgpu's software adapter.
    ///
    /// `size` is the physical pixel size. The viewport scale is 1. A count
    /// of zero leaves the clear colour. A higher count paints a bar of the
    /// meter colour from the left edge, `count / capacity` of the width.
    /// This allocates and waits on the GPU. It is not for the audio thread.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`draw_frame`](crate::draw_frame).
    pub fn draw(self, size: FrameSize, clear: ClearColour) -> Result<Frame, FrameError> {
        draw_scene(size, clear, move |renderer| {
            paint_bar(renderer, size, self.count, self.capacity);
        })
    }
}

/// Widths, heights, and voice counts used here fit the exact range of `f32`
/// for any capacity a synth editor will pass. A capacity past `2^24` would
/// round, which this meter does not try to preserve.
fn unit(value: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    {
        value as f32
    }
}

fn paint_bar(renderer: &mut iced_wgpu::Renderer, size: FrameSize, count: u32, capacity: u32) {
    let bounds = iced_wgpu::core::Rectangle {
        x: 0.0,
        y: 0.0,
        width: unit(size.width),
        height: unit(size.height),
    };
    paint_in(renderer, bounds, count, capacity);
}

pub(crate) fn paint_in(
    renderer: &mut iced_wgpu::Renderer,
    bounds: iced_wgpu::core::Rectangle,
    count: u32,
    capacity: u32,
) {
    use iced_wgpu::core::Renderer as _;

    if count == 0 || capacity == 0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let width = bounds.width * unit(count) / unit(capacity);
    let quad = iced_wgpu::core::renderer::Quad {
        bounds: iced_wgpu::core::Rectangle {
            x: bounds.x,
            y: bounds.y,
            width,
            height: bounds.height,
        },
        ..iced_wgpu::core::renderer::Quad::default()
    };
    renderer.fill_quad(
        quad,
        iced_wgpu::core::Color {
            r: VOICE_METER_COLOUR.red,
            g: VOICE_METER_COLOUR.green,
            b: VOICE_METER_COLOUR.blue,
            a: VOICE_METER_COLOUR.alpha,
        },
    );
}

/// Why a [`VoiceMeter`] was not created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceMeterError {
    /// `capacity` is zero, so the bar has no slots.
    EmptyCapacity,
}

impl std::fmt::Display for VoiceMeterError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyCapacity => write!(formatter, "voice meter capacity is zero"),
        }
    }
}

impl std::error::Error for VoiceMeterError {}

#[cfg(test)]
mod tests {
    use super::{VoiceMeter, VoiceMeterError};
    use crate::{ClearColour, FrameError, FrameSize};

    #[test]
    fn each_integer_from_0_to_8_is_the_meter_value() {
        for count in 0..=8 {
            let meter = VoiceMeter::new(count, 8).expect("capacity");
            assert_eq!(meter.count(), count);
            assert_eq!(meter.capacity(), 8);
        }
    }

    #[test]
    fn capacity_is_the_callers_and_a_larger_count_is_clamped() {
        let meter = VoiceMeter::new(4, 16).expect("capacity");
        assert_eq!(meter.count(), 4);
        assert_eq!(meter.capacity(), 16);
        assert_eq!(VoiceMeter::new(9, 8).expect("clamped").count(), 8);
    }

    #[test]
    fn a_capacity_of_zero_is_refused() {
        assert_eq!(
            VoiceMeter::new(1, 0).expect_err("empty"),
            VoiceMeterError::EmptyCapacity
        );
    }

    #[test]
    fn headless_frame_differs_between_zero_and_eight_voices() {
        let size = FrameSize {
            width: 80,
            height: 16,
        };
        let clear = ClearColour::rgba(0.05, 0.05, 0.08, 1.0);
        let zero = match VoiceMeter::new(0, 8).expect("zero").draw(size, clear) {
            Ok(frame) => frame,
            Err(FrameError::NoSoftwareAdapter { .. }) if cfg!(target_os = "macos") => return,
            Err(error) => panic!("zero voices: {error}"),
        };
        let eight = VoiceMeter::new(8, 8)
            .expect("eight")
            .draw(size, clear)
            .expect("eight voices");
        assert!(
            zero.pixels != eight.pixels,
            "a count of 0 and 8 painted the same frame"
        );
    }
}
