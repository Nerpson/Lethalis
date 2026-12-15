// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! One cubic-bezier cable that fades around the cursor.
//!
//! Control points sag downward. The CPU tessellates 32 segments. The shader
//! fades the ribbon with `smoothstep` of radii 24 and 96 logical pixels,
//! multiplied by the viewport scale. The widget does not take the pointer.

use iced_wgpu::core::mouse::{self, Interaction};
use iced_wgpu::core::{Point, Rectangle};
use iced_widget::shader::Program;

use crate::gpu::CablePrimitive;

#[cfg(test)]
use crate::{ClearColour, Frame, FrameError, FrameSize};

/// Half-width of the ribbon in logical pixels.
const RIBBON_HALF_WIDTH: f32 = 8.0;

/// Clear colour of the headless cable probe, sRGB.
#[cfg(test)]
const PROBE_CLEAR: ClearColour = ClearColour::rgba(16.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0, 1.0);

/// Cable colour of the headless probe, sRGB.
#[cfg(test)]
const PROBE_CABLE: [f32; 4] = [200.0 / 255.0, 40.0 / 255.0, 160.0 / 255.0, 1.0];

/// Segments in one cable. ADR-0005 measured 32.
pub const SEGMENTS: usize = 32;

/// Inner fade radius in logical pixels. The ribbon is clear at this distance.
pub const FADE_INNER: f32 = 24.0;

/// Outer fade radius in logical pixels. The ribbon is solid beyond this.
pub const FADE_OUTER: f32 = 96.0;

/// A cable between two dummy ports, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cable {
    /// Start port.
    pub from: Point,
    /// End port.
    pub to: Point,
    /// Extra downward sag of the control points, in logical pixels.
    ///
    /// Screen Y grows downward, so a positive sag bows the cable down.
    pub sag: f32,
    /// Straight sRGB colour, components in `0.0..=1.0`.
    pub color: [f32; 4],
}

impl Cable {
    /// A cable from `from` to `to` with no extra sag.
    #[must_use]
    pub const fn between(from: Point, to: Point, color: [f32; 4]) -> Self {
        Self {
            from,
            to,
            sag: 0.0,
            color,
        }
    }

    /// Sets the downward sag in logical pixels.
    #[must_use]
    pub const fn with_sag(mut self, sag: f32) -> Self {
        self.sag = sag;
        self
    }

    /// The two control points. Both sit at or below the straight chord.
    #[must_use]
    pub fn control_points(self) -> (Point, Point) {
        let dx = self.to.x - self.from.x;
        let dy = self.to.y - self.from.y;
        let sag = if self.sag.is_finite() {
            self.sag.max(0.0)
        } else {
            0.0
        };
        (
            Point::new(self.from.x + dx * 0.33, self.from.y + dy * 0.15 + sag),
            Point::new(self.from.x + dx * 0.66, self.from.y + dy * 0.85 + sag * 0.9),
        )
    }

    /// The iced shader widget. It fills the size the caller sets.
    ///
    /// Pointer events are not captured, and the cursor interaction is
    /// [`Interaction::None`], so a control underneath still receives the drag.
    #[must_use]
    pub fn widget<Message>(self) -> iced_widget::Shader<Message, Self> {
        iced_widget::Shader::new(self)
    }

    /// Tessellated ribbon. Each of the [`SEGMENTS`] becomes two triangles.
    #[must_use]
    pub fn tessellate(self) -> Vec<RibbonVertex> {
        let (c1, c2) = self.control_points();
        let mut points = Vec::with_capacity(SEGMENTS + 1);
        for step in 0..=SEGMENTS {
            let t = unit(step, SEGMENTS);
            points.push(cubic(self.from, c1, c2, self.to, t));
        }
        let normals: Vec<[f32; 2]> = (0..points.len())
            .map(|index| {
                let prev = points[index.saturating_sub(1)];
                let next = points[(index + 1).min(points.len() - 1)];
                unit_normal(next.x - prev.x, next.y - prev.y)
            })
            .collect();
        let mut vertices = Vec::with_capacity(SEGMENTS * 6);
        for index in 0..SEGMENTS {
            let left_0 = ribbon_vertex(points[index], normals[index], -1.0, self.color);
            let right_0 = ribbon_vertex(points[index], normals[index], 1.0, self.color);
            let left_1 = ribbon_vertex(points[index + 1], normals[index + 1], -1.0, self.color);
            let right_1 = ribbon_vertex(points[index + 1], normals[index + 1], 1.0, self.color);
            vertices.extend([left_0, right_0, left_1, right_0, right_1, left_1]);
        }
        vertices
    }

    /// Sampled distance from `point` to the cubic, for a later hit-test.
    ///
    /// The sample is 48 steps along the same control points as [`Self::tessellate`].
    /// It is not the shader.
    #[must_use]
    pub fn distance_to(self, point: Point) -> f32 {
        let (c1, c2) = self.control_points();
        let mut best = f32::MAX;
        let steps = 48_usize;
        for step in 0..=steps {
            let on_curve = cubic(self.from, c1, c2, self.to, unit(step, steps));
            best = best.min(distance(point, on_curve));
        }
        best
    }
}

impl<Message> Program<Message> for Cable {
    type State = ();
    type Primitive = CablePrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        CablePrimitive {
            vertices: self.tessellate(),
            cursor: cursor.position(),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Interaction {
        // `None` is what lets an iced stack pass the cursor through. Any
        // other interaction levitates the cursor and the control below
        // stops seeing the drag.
        Interaction::None
    }
}

/// One corner of the tessellated ribbon, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibbonVertex {
    /// Position in logical pixels.
    pub position: [f32; 2],
    /// `-1` on one edge and `+1` on the other.
    pub side: f32,
    /// Straight sRGB colour.
    pub color: [f32; 4],
}

/// Physical fade radii. Logical 24 and 96, multiplied by `scale`.
#[must_use]
pub fn fade_radii(scale: f32) -> (f32, f32) {
    let scale = if scale.is_finite() {
        scale.max(0.0)
    } else {
        0.0
    };
    (FADE_INNER * scale, FADE_OUTER * scale)
}

/// `smoothstep(inner, outer, distance)`, the shader's cursor fade.
///
/// Zero at and inside `inner`, one at and beyond `outer`.
#[must_use]
pub fn cursor_fade(distance: f32, inner: f32, outer: f32) -> f32 {
    let span = outer - inner;
    if span.abs() < 1.0e-5 {
        return if distance >= outer { 1.0 } else { 0.0 };
    }
    let t = ((distance - inner) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// sRGB colour converted to linear light for the sRGB frame target.
pub(crate) fn linear_colour(color: [f32; 4]) -> [f32; 4] {
    [
        linear_channel(color[0]),
        linear_channel(color[1]),
        linear_channel(color[2]),
        color[3],
    ]
}

fn linear_channel(value: f32) -> f32 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn cubic(p0: Point, p1: Point, p2: Point, p3: Point, t: f32) -> Point {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    Point::new(
        uu * u * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + tt * t * p3.x,
        uu * u * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + tt * t * p3.y,
    )
}

fn distance(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

fn unit_normal(dx: f32, dy: f32) -> [f32; 2] {
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0e-4 {
        [0.0, 1.0]
    } else {
        [-dy / len, dx / len]
    }
}

fn ribbon_vertex(point: Point, normal: [f32; 2], side: f32, color: [f32; 4]) -> RibbonVertex {
    RibbonVertex {
        position: [
            point.x + normal[0] * RIBBON_HALF_WIDTH * side,
            point.y + normal[1] * RIBBON_HALF_WIDTH * side,
        ],
        side,
        color,
    }
}

fn unit(step: usize, steps: usize) -> f32 {
    // The step counts here are 32 and 48.
    #[allow(clippy::cast_precision_loss)]
    {
        step as f32 / steps as f32
    }
}

/// Draw the probe cable on the headless software adapter.
#[cfg(test)]
fn draw_fading_cable(scale: f32) -> Result<Frame, FrameError> {
    let size = probe_size();
    let logical_w = as_f32(size.width) / scale;
    let logical_h = as_f32(size.height) / scale;
    let cable = Cable::between(
        Point::new(8.0, logical_h * 0.5),
        Point::new(logical_w - 8.0, logical_h * 0.5),
        PROBE_CABLE,
    );
    let cursor = Point::new(logical_w * 0.5, logical_h * 0.5);
    crate::frame::draw_prepared_frame(size, scale, PROBE_CLEAR, |renderer, _viewport| {
        paint_cable(renderer, &cable, cursor, logical_w, logical_h);
    })
}

#[cfg(test)]
fn paint_cable(
    renderer: &mut iced_wgpu::Renderer,
    cable: &Cable,
    cursor: Point,
    logical_w: f32,
    logical_h: f32,
) {
    use iced_wgpu::core::layout::{Layout, Limits};
    use iced_wgpu::core::widget::{Tree, Widget};
    use iced_wgpu::core::{Length, Size};
    use iced_widget::core::renderer::Style;

    let mut shader = cable
        .widget::<()>()
        .width(Length::Fixed(logical_w))
        .height(Length::Fixed(logical_h));
    let shader_widget: &dyn Widget<(), (), iced_wgpu::Renderer> = &shader;
    let mut tree = Tree::new(shader_widget);
    let limits = Limits::new(Size::ZERO, Size::new(logical_w, logical_h));
    let node =
        Widget::<(), (), iced_wgpu::Renderer>::layout(&mut shader, &mut tree, renderer, &limits);
    let layout = Layout::new(&node);
    let viewport = Rectangle::with_size(Size::new(logical_w, logical_h));
    Widget::<(), (), iced_wgpu::Renderer>::draw(
        &shader,
        &tree,
        renderer,
        &(),
        &Style::default(),
        layout,
        mouse::Cursor::Available(cursor),
        &viewport,
    );
}

/// Whether a drag on the cable reaches the control underneath.
///
/// On macOS wgpu has no software adapter, so the check cannot run and this
/// returns true. Linux and Windows must actually deliver the drag.
#[cfg(test)]
#[must_use]
fn drag_reaches_the_control_underneath() -> bool {
    match crate::frame::with_software_renderer(drag_messages) {
        Ok(messages) => messages.contains(&Under::Pressed) && messages.contains(&Under::Dragged),
        Err(FrameError::NoSoftwareAdapter { .. }) if cfg!(target_os = "macos") => true,
        Err(_) => false,
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Under {
    Pressed,
    Dragged,
}

#[cfg(test)]
fn drag_messages(renderer: &mut iced_wgpu::Renderer) -> Vec<Under> {
    use iced_wgpu::core::clipboard::Null;
    use iced_wgpu::core::layout::{Layout, Limits};
    use iced_wgpu::core::widget::{Tree, Widget};
    use iced_wgpu::core::{Event, Length, Shell, Size};
    use iced_widget::{mouse_area, space};

    let logical = 80.0;
    let cable = Cable::between(
        Point::new(4.0, logical * 0.5),
        Point::new(logical - 4.0, logical * 0.5),
        PROBE_CABLE,
    )
    .widget::<Under>()
    .width(Length::Fixed(logical))
    .height(Length::Fixed(logical));
    let under = mouse_area(
        space()
            .width(Length::Fixed(logical))
            .height(Length::Fixed(logical)),
    )
    .on_press(Under::Pressed)
    .on_move(|_| Under::Dragged);
    let mut layers: iced_widget::Stack<'_, Under, (), iced_wgpu::Renderer> =
        iced_widget::stack![under, cable]
            .width(Length::Fixed(logical))
            .height(Length::Fixed(logical));
    let layers_widget: &dyn Widget<Under, (), iced_wgpu::Renderer> = &layers;
    let mut tree = Tree::new(layers_widget);
    let node = layers.layout(
        &mut tree,
        renderer,
        &Limits::new(Size::ZERO, Size::new(logical, logical)),
    );
    let layout = Layout::new(&node);
    let bounds = Rectangle::with_size(Size::new(logical, logical));
    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);
    let mut clipboard = Null;
    let center = mouse::Cursor::Available(Point::new(logical * 0.5, logical * 0.5));
    Widget::update(
        &mut layers,
        &mut tree,
        &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        layout,
        center,
        renderer,
        &mut clipboard,
        &mut shell,
        &bounds,
    );
    let dragged = mouse::Cursor::Available(Point::new(logical * 0.5 + 6.0, logical * 0.5));
    Widget::update(
        &mut layers,
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(logical * 0.5 + 6.0, logical * 0.5),
        }),
        layout,
        dragged,
        renderer,
        &mut clipboard,
        &mut shell,
        &bounds,
    );
    messages
}

#[cfg(test)]
fn as_f32(value: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    {
        value as f32
    }
}

/// A probe frame large enough for a 60 px sample along the ribbon.
#[cfg(test)]
#[must_use]
fn probe_size() -> FrameSize {
    FrameSize {
        width: 480,
        height: 240,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Cable, FrameError, SEGMENTS, cursor_fade, drag_reaches_the_control_underneath,
        draw_fading_cable, fade_radii, probe_size,
    };
    use iced_wgpu::core::Point;

    fn straight() -> Cable {
        Cable::between(
            Point::new(8.0, 120.0),
            Point::new(472.0, 120.0),
            [200.0 / 255.0, 40.0 / 255.0, 160.0 / 255.0, 1.0],
        )
    }

    #[test]
    fn control_points_sag_downward() {
        let cable = straight().with_sag(40.0);
        let (first, second) = cable.control_points();
        assert!(
            first.y > cable.from.y && second.y > cable.to.y,
            "control points {first:?} {second:?} should sit below the ports"
        );
        let ribbon = cable.tessellate();
        assert_eq!(ribbon.len(), SEGMENTS * 6, "32 segments, 6 vertices each");
    }

    #[test]
    fn sampled_distance_is_the_hit_test() {
        let cable = straight().with_sag(40.0);
        let on_port = cable.distance_to(cable.from);
        let off_cable = cable.distance_to(Point::new(cable.from.x, cable.from.y - 80.0));
        assert!(on_port < 1.0, "port distance {on_port}");
        assert!(
            off_cable > on_port + 40.0,
            "off-cable {off_cable} should be farther than the port {on_port}"
        );
    }

    #[test]
    fn fade_radii_match_the_measured_smoothstep() {
        assert_eq!(fade_radii(1.0), (24.0, 96.0));
        assert_eq!(fade_radii(2.0), (48.0, 192.0));
        let mid = cursor_fade(60.0, 24.0, 96.0);
        assert!(
            (mid - 0.5).abs() < 1.0e-5,
            "60 px between 24 and 96 is the smoothstep midpoint, got {mid}"
        );
        let wider = cursor_fade(60.0, 48.0, 192.0);
        assert!(
            wider < mid,
            "scale 2 radii must hide more of the cable at 60 px ({wider} vs {mid})"
        );
    }

    #[test]
    fn the_cable_does_not_take_the_pointer() {
        assert!(
            drag_reaches_the_control_underneath(),
            "a drag on the cable must reach the control underneath"
        );
    }

    #[test]
    fn software_adapter_fades_the_cable_around_the_cursor() {
        let Some(scale_1) = fading_frame(1.0) else {
            return;
        };
        let size = probe_size();
        assert_software_frame(&scale_1, size);
        let center = pixel(&scale_1, 240, 120);
        let sixty = pixel(&scale_1, 300, 120);
        let clear = [16, 18, 24];
        let cable = [200, 40, 160];
        assert_near(
            center,
            clear,
            2,
            "cursor pixel should be the cleared background",
        );
        let mid_fade = cursor_fade(60.0, 24.0, 96.0);
        assert_near(
            sixty,
            blend(cable, clear, mid_fade),
            3,
            "60 px matches smoothstep of radii 24 and 96",
        );

        let Some(scale_2) = fading_frame(2.0) else {
            return;
        };
        assert_software_frame(&scale_2, size);
        let sixty_2 = pixel(&scale_2, 300, 120);
        let wide_fade = cursor_fade(60.0, 48.0, 192.0);
        assert!(
            wide_fade < mid_fade,
            "scale 2 radii 48 and 192 hide more at 60 px"
        );
        assert_near(
            sixty_2,
            blend(cable, clear, wide_fade),
            3,
            "scale 2 pixel matches the wider hole",
        );
    }

    fn fading_frame(scale: f32) -> Option<crate::Frame> {
        match draw_fading_cable(scale) {
            Ok(frame) => Some(frame),
            Err(FrameError::NoSoftwareAdapter { .. }) if cfg!(target_os = "macos") => None,
            Err(error) => panic!("scale {scale} frame: {error}"),
        }
    }

    fn assert_software_frame(frame: &crate::Frame, size: crate::FrameSize) {
        assert!(frame.adapter.software, "{}", frame.adapter.name);
        assert_eq!(frame.width, size.width);
        assert_eq!(frame.height, size.height);
        if cfg!(target_os = "linux") {
            assert!(
                frame.adapter.name.to_lowercase().contains("llvmpipe"),
                "{}",
                frame.adapter.name
            );
        }
    }

    fn pixel(frame: &crate::Frame, x: u32, y: u32) -> [u8; 3] {
        let px = frame.pixel(x, y).expect("pixel");
        [px[0], px[1], px[2]]
    }

    fn assert_near(actual: [u8; 3], expected: [u8; 3], tolerance: i32, what: &str) {
        for channel in 0..3 {
            let delta = i32::from(actual[channel]) - i32::from(expected[channel]);
            assert!(
                delta.abs() <= tolerance,
                "{what}: {actual:?} vs {expected:?}"
            );
        }
    }

    /// Linear blend of two sRGB colours, then encoded back to 8-bit sRGB.
    ///
    /// The headless frame is an sRGB target, so the shader fade is blended
    /// in linear light. `fade` is the smoothstep hole: 0 is the clear colour.
    fn blend(src: [u8; 3], dst: [u8; 3], fade: f32) -> [u8; 3] {
        let mut out = [0; 3];
        for channel in 0..3 {
            let mixed = linear(src[channel]) * fade + linear(dst[channel]) * (1.0 - fade);
            out[channel] = encode(mixed);
        }
        out
    }

    fn linear(byte: u8) -> f32 {
        let u = f32::from(byte) / 255.0;
        if u <= 0.04045 {
            u / 12.92
        } else {
            ((u + 0.055) / 1.055).powf(2.4)
        }
    }

    fn encode(linear: f32) -> u8 {
        let encoded = if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        let scaled = (encoded.clamp(0.0, 1.0) * 255.0).round();
        if scaled <= 0.0 {
            0
        } else if scaled >= 255.0 {
            255
        } else {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                scaled as u8
            }
        }
    }
}
