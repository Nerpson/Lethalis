// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! One normalised knob.
//!
//! A new target eases in over 200 ms with cubic in-out, the motion ADR-0005
//! recorded. Dragging up raises the value. The value stays in
//! `0..=1`. There is no modulation ring.

use std::time::Duration;

use iced_wgpu::core::Renderer as _;
use iced_wgpu::core::animation::{Animation, Easing};
use iced_wgpu::core::time::Instant;

use crate::frame::draw_scene;
use crate::{ClearColour, Frame, FrameError, FrameSize};

/// Logical pixels of upward drag that sweep the knob from 0 to 1.
const DRAG_PIXELS: f32 = 180.0;

/// How long a new target takes to arrive.
const EASE: Duration = Duration::from_millis(200);

/// A single normalised knob.
///
/// `0.0` is the start of the travel and `1.0` is the end. The drawn position
/// follows the eased value, not the target, until the ease finishes.
#[derive(Clone, Debug)]
pub struct Knob {
    motion: Animation<f32>,
    target: f32,
}

impl Knob {
    /// Upward drag, in logical pixels, that moves the knob across its whole range.
    pub const DRAG_PIXELS: f32 = DRAG_PIXELS;

    /// Duration of the cubic in-out ease.
    pub const EASE: Duration = EASE;

    /// A knob already resting on `value`.
    ///
    /// Values outside `0..=1` are clamped.
    #[must_use]
    pub fn new(value: f32) -> Self {
        let value = value.clamp(0.0, 1.0);
        Self {
            motion: Animation::new(value).quick().easing(Easing::EaseInOutCubic),
            target: value,
        }
    }

    /// The value the ease is moving towards.
    #[must_use]
    pub fn target(&self) -> f32 {
        self.target
    }

    /// Start easing toward `value` at `at`.
    pub fn set_target(&mut self, value: f32, at: Instant) {
        let value = value.clamp(0.0, 1.0);
        self.target = value;
        self.motion.go_mut(value, at);
    }

    /// The position to draw at `at`, in `0..=1`.
    #[must_use]
    pub fn eased(&self, at: Instant) -> f32 {
        self.motion
            .interpolate_with(|value| value, at)
            .clamp(0.0, 1.0)
    }

    /// Where a vertical drag leaves a knob that started at `origin`.
    ///
    /// `upward_px` is positive when the pointer moves up. The result is clamped
    /// to `0..=1`.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_widgets::Knob;
    ///
    /// assert_eq!(Knob::value_after_drag(0.0, Knob::DRAG_PIXELS), 1.0);
    /// assert_eq!(Knob::value_after_drag(0.2, -1_000.0), 0.0);
    /// ```
    #[must_use]
    pub fn value_after_drag(origin: f32, upward_px: f32) -> f32 {
        (origin + upward_px / Self::DRAG_PIXELS).clamp(0.0, 1.0)
    }

    /// Apply an upward drag to the current target and return the new target.
    pub fn drag(&mut self, upward_px: f32, at: Instant) -> f32 {
        let next = Self::value_after_drag(self.target, upward_px);
        self.set_target(next, at);
        next
    }

    /// Draw the eased position into one headless frame.
    ///
    /// The face is a disc. The indicator sits on that disc and travels a 270°
    /// arc, from the lower left at 0 to the lower right at 1.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`draw_frame`](crate::draw_frame).
    pub fn draw(&self, size: FrameSize) -> Result<Frame, FrameError> {
        let value = self.eased(Instant::now());
        draw_scene(size, BACKGROUND, |renderer| paint(renderer, size, value))
    }
}

pub(crate) const BACKGROUND: ClearColour =
    ClearColour::rgba(16.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 1.0);

fn paint(renderer: &mut iced_wgpu::Renderer, size: FrameSize, value: f32) {
    let bounds = iced_wgpu::core::Rectangle {
        x: 0.0,
        y: 0.0,
        width: logical_px(size.width),
        height: logical_px(size.height),
    };
    paint_in(renderer, bounds, value);
}

pub(crate) fn paint_in(
    renderer: &mut iced_wgpu::Renderer,
    bounds: iced_wgpu::core::Rectangle,
    value: f32,
) {
    use iced_wgpu::core::{Color, Point};

    let center = Point::new(
        bounds.x + bounds.width * 0.5,
        bounds.y + bounds.height * 0.5,
    );
    let radius = (bounds.width.min(bounds.height) * 0.34).clamp(12.0, 48.0);
    fill_disc(renderer, center, radius, Color::from_rgb8(40, 42, 48));

    let tip = indicator_center(value, center, radius);
    let mark = (radius * 0.28).clamp(6.0, 12.0);
    fill_disc(renderer, tip, mark * 0.5, Color::from_rgb8(240, 96, 48));
}

fn fill_disc(
    renderer: &mut iced_wgpu::Renderer,
    center: iced_wgpu::core::Point,
    radius: f32,
    color: iced_wgpu::core::Color,
) {
    use iced_wgpu::core::{Rectangle, Size, renderer::Quad};

    renderer.fill_quad(
        Quad {
            bounds: Rectangle::new(
                iced_wgpu::core::Point::new(center.x - radius, center.y - radius),
                Size::new(radius * 2.0, radius * 2.0),
            ),
            border: iced_wgpu::core::Border::default().rounded(radius),
            ..Quad::default()
        },
        color,
    );
}

/// Indicator centre for `value` in `0..=1`.
///
/// The arc starts at 135° (lower left when y grows downward) and sweeps 270°.
fn indicator_center(
    value: f32,
    center: iced_wgpu::core::Point,
    radius: f32,
) -> iced_wgpu::core::Point {
    let theta = 135.0_f32.to_radians() + value.clamp(0.0, 1.0) * 270.0_f32.to_radians();
    let distance = radius * 0.62;
    iced_wgpu::core::Point::new(
        center.x + theta.cos() * distance,
        center.y + theta.sin() * distance,
    )
}

fn logical_px(value: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    {
        value as f32
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use iced_wgpu::core::time::Instant;

    use super::Knob;
    use crate::{FrameError, FrameSize};

    const FRAME: FrameSize = FrameSize {
        width: 80,
        height: 80,
    };

    fn close(actual: f32, expected: f32) {
        let delta = (actual - expected).abs();
        assert!(delta < 0.01, "eased {actual} expected {expected}");
    }

    #[test]
    fn ease_is_cubic_in_out_over_200_ms() {
        let start = Instant::now();
        let mut knob = Knob::new(0.0);
        knob.set_target(1.0, start);

        close(knob.eased(start), 0.0);
        close(knob.eased(start + Duration::from_millis(100)), 0.5);
        close(knob.eased(start + Duration::from_millis(200)), 1.0);
        // A quarter of the way through, cubic in-out is 0.0625. Linear would be 0.25.
        close(knob.eased(start + Duration::from_millis(50)), 0.0625);
    }

    #[test]
    fn drag_stays_inside_the_normalised_range() {
        let mut knob = Knob::new(0.25);
        let at = Instant::now();
        let raised = knob.drag(90.0, at);
        assert!((0.0..=1.0).contains(&raised));
        assert!(
            raised > 0.25,
            "upward drag should raise the value, got {raised}"
        );
        assert_eq!(knob.target(), raised);

        let mut low = Knob::new(0.1);
        assert_eq!(low.drag(-1_000.0, at), 0.0);
        let mut high = Knob::new(0.9);
        assert_eq!(high.drag(1_000.0, at), 1.0);
    }

    #[test]
    fn headless_frames_differ_between_zero_and_one() {
        let low = Knob::new(0.0).draw(FRAME);
        let high = Knob::new(1.0).draw(FRAME);
        match (low, high) {
            (
                Err(FrameError::NoSoftwareAdapter { .. }),
                Err(FrameError::NoSoftwareAdapter { .. }),
            ) if cfg!(target_os = "macos") => {}
            (Ok(low), Ok(high)) => {
                assert_eq!(low.width, FRAME.width);
                assert_eq!(high.width, FRAME.width);
                assert_eq!(low.height, FRAME.height);
                assert_eq!(high.height, FRAME.height);
                let sampled =
                    (0..low.pixels.len()).find(|&index| low.pixels[index] != high.pixels[index]);
                assert!(
                    sampled.is_some(),
                    "value 0 and value 1 painted the same frame"
                );
            }
            (low, high) => panic!("knob frames: {low:?} {high:?}"),
        }
    }
}
