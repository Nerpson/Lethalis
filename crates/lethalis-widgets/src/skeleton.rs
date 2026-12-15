// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! One headless frame of the skeleton editor.
//!
//! The frame holds a resting knob, the voice-count meter, and one cable
//! between two ports the caller chooses. Positions are logical pixels, so
//! the editor crate never names an iced type. The cable is painted above
//! the controls and fades around the cursor.

use iced_wgpu::core::time::Instant;

use crate::cable::{Cable, paint_cable};
use crate::frame::draw_scaled;
use crate::knob::{self, Knob};
use crate::voice_meter::{self, VoiceMeter};
use crate::{ClearColour, Frame, FrameError, FrameSize};

/// sRGB colour of the skeleton cable.
///
/// The same magenta the cable probe uses, so a headless sample can tell the
/// ribbon from the dark clear colour.
const CABLE_COLOUR: [f32; 4] = [200.0 / 255.0, 40.0 / 255.0, 160.0 / 255.0, 1.0];

/// A point in logical pixels. Y grows downward.
///
/// # Examples
///
/// ```
/// use lethalis_widgets::LogicalPoint;
///
/// let port = LogicalPoint::new(24.0, 36.0);
/// assert_eq!(port.x, 24.0);
/// assert_eq!(port.y, 36.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogicalPoint {
    /// Distance from the left edge.
    pub x: f32,
    /// Distance from the top edge.
    pub y: f32,
}

impl LogicalPoint {
    /// A point at `(x, y)`.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// An axis-aligned rectangle in logical pixels.
///
/// # Examples
///
/// ```
/// use lethalis_widgets::LogicalRect;
///
/// let meter = LogicalRect::new(16.0, 168.0, 328.0, 20.0);
/// assert_eq!(meter.width, 328.0);
/// assert_eq!(meter.height, 20.0);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogicalRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width. A non-positive width paints nothing.
    pub width: f32,
    /// Height. A non-positive height paints nothing.
    pub height: f32,
}

impl LogicalRect {
    /// A rectangle with its top-left corner at `(x, y)`.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// What one skeleton frame paints.
///
/// The knob is drawn already resting on [`Self::knob`]. The 200 ms ease
/// belongs to [`Knob`] when a live view keeps one; this snapshot does not
/// replay it. The meter clamps [`Self::voices`] to [`Self::capacity`].
///
/// # Examples
///
/// ```
/// use lethalis_widgets::{LogicalPoint, LogicalRect, Skeleton};
///
/// let scene = Skeleton {
///     knob: 0.42,
///     voices: 3,
///     capacity: 8,
///     knob_bounds: LogicalRect::new(132.0, 52.0, 96.0, 96.0),
///     meter_bounds: LogicalRect::new(16.0, 168.0, 328.0, 20.0),
///     cable_from: LogicalPoint::new(24.0, 36.0),
///     cable_to: LogicalPoint::new(336.0, 36.0),
///     sag: 12.0,
///     cursor: LogicalPoint::new(180.0, 100.0),
/// };
/// assert_eq!(scene.voices, 3);
/// assert_eq!(scene.capacity, 8);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skeleton {
    /// Knob position in `0..=1`. Values outside that range are clamped.
    pub knob: f32,
    /// Voices sounding. A count above [`Self::capacity`] fills the meter.
    pub voices: u32,
    /// Slots on the meter. Zero paints no bar.
    pub capacity: u32,
    /// Where the knob sits.
    pub knob_bounds: LogicalRect,
    /// Where the meter sits.
    pub meter_bounds: LogicalRect,
    /// Dummy port the cable leaves.
    pub cable_from: LogicalPoint,
    /// Dummy port the cable arrives at.
    pub cable_to: LogicalPoint,
    /// Extra downward sag of the cable, in logical pixels.
    pub sag: f32,
    /// Cursor the cable fades around.
    pub cursor: LogicalPoint,
}

/// Draw `scene` on the software adapter.
///
/// `size` is the physical surface. `scale` is the viewport scale. The
/// controls and the cable are placed in logical pixels. A zero side, or a
/// scale that is not positive, is refused before a device is created.
///
/// The clear colour is the dark background the knob uses, sRGB
/// `(16, 18, 24)`. The cable is painted last, above the knob and the meter.
///
/// # Errors
///
/// Returns the same errors as [`draw_frame`](crate::draw_frame). A scale that
/// is not positive returns [`FrameError::Draw`] and does not create a device.
pub fn draw_skeleton(size: FrameSize, scale: f32, scene: &Skeleton) -> Result<Frame, FrameError> {
    let clear: ClearColour = knob::BACKGROUND;
    draw_scaled(size, scale, clear, |renderer, viewport| {
        let logical = viewport.logical_size();
        let knob = Knob::new(scene.knob);
        knob::paint_in(
            renderer,
            iced_rect(scene.knob_bounds),
            knob.eased(Instant::now()),
        );
        if let Ok(meter) = VoiceMeter::new(scene.voices, scene.capacity) {
            voice_meter::paint_in(
                renderer,
                iced_rect(scene.meter_bounds),
                meter.count(),
                meter.capacity(),
            );
        }
        let cable = Cable::between(
            iced_point(scene.cable_from),
            iced_point(scene.cable_to),
            CABLE_COLOUR,
        )
        .with_sag(scene.sag);
        paint_cable(
            renderer,
            &cable,
            iced_point(scene.cursor),
            logical.width,
            logical.height,
        );
    })
}

fn iced_rect(bounds: LogicalRect) -> iced_wgpu::core::Rectangle {
    iced_wgpu::core::Rectangle {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    }
}

fn iced_point(point: LogicalPoint) -> iced_wgpu::core::Point {
    iced_wgpu::core::Point::new(point.x, point.y)
}
