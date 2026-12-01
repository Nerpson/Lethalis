// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! The spike scene: three ports, one knob, and the cables that join them.
//!
//! The knob's indicator eases with iced's [`Animation`] in the editor. The
//! ring dot is ambient motion, driven by a phase the editor advances at the
//! frame cap.

use iced_baseview::alignment;
use iced_baseview::core::text::Alignment as TextAlign;
use iced_baseview::mouse;
use iced_baseview::widget::canvas::{self, Path, Stroke};
use iced_baseview::widget::Action;
use iced_baseview::{Color, Event, Point, Rectangle, Renderer, Size, Theme};

use crate::cable::{distance, ring_anchor, Cable};

const BG: Color = Color::from_rgb(0.055, 0.060, 0.078);
const CARD: Color = Color::from_rgb(0.12, 0.13, 0.16);
const INK: Color = Color::from_rgb(0.93, 0.91, 0.87);
const MUTED: Color = Color::from_rgb(0.62, 0.60, 0.56);
const MAGENTA: [f32; 4] = [0.91, 0.36, 0.60, 1.0];
const CYAN: [f32; 4] = [0.28, 0.78, 0.84, 1.0];
const AMBER: [f32; 4] = [0.95, 0.70, 0.32, 1.0];

/// Where the ports and the knob sit, in widget-local logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Anchors {
    /// LFO output port.
    pub lfo: Point,
    /// Envelope output port.
    pub env: Point,
    /// Filter input port.
    pub filter: Point,
    /// Knob centre.
    pub knob: Point,
    /// Knob face radius. The modulation ring sits just outside it.
    pub knob_radius: f32,
}

/// Layout shared by the canvas and the cable overlay, so ribbons meet the ports.
#[must_use]
pub fn anchors_for(size: Size) -> Anchors {
    let w = size.width.max(1.0);
    let h = size.height.max(1.0);
    let knob_radius = (w.min(h) * 0.145).clamp(48.0, 86.0);
    Anchors {
        lfo: Point::new(w * 0.18, h * 0.36),
        env: Point::new(w * 0.18, h * 0.68),
        filter: Point::new(w * 0.84, h * 0.32),
        knob: Point::new(w * 0.56, h * 0.48),
        knob_radius,
    }
}

/// The four demo cables. Activity on the LFO cable follows `lfo` (0–1).
#[must_use]
pub fn demo_cables(anchors: Anchors, lfo: f32, age_secs: f32) -> Vec<Cable> {
    let ring = anchors.knob_radius + 14.0;
    let lfo_value = lfo.clamp(0.0, 1.0);
    vec![
        Cable {
            from: anchors.lfo,
            to: ring_anchor(anchors.knob, ring, anchors.lfo),
            color: MAGENTA,
            amount: 0.85,
            activity: 0.35 + 0.65 * lfo_value,
            age_secs,
            sag: 36.0,
        },
        Cable {
            from: anchors.lfo,
            to: anchors.filter,
            color: CYAN,
            amount: 0.45,
            activity: 0.7,
            age_secs,
            sag: 28.0,
        },
        Cable {
            from: anchors.env,
            to: ring_anchor(anchors.knob, ring, anchors.env),
            color: AMBER,
            amount: 0.4,
            activity: 0.55,
            age_secs,
            sag: 22.0,
        },
        Cable {
            from: anchors.env,
            to: anchors.filter,
            color: [0.78, 0.48, 0.72, 1.0],
            amount: 0.28,
            activity: 0.45,
            age_secs,
            sag: 70.0,
        },
    ]
}

/// Drag bookkeeping kept in the canvas widget tree.
#[derive(Debug, Default)]
pub struct KnobDrag {
    active: bool,
    origin_y: f32,
    origin_value: f32,
}

/// The body drawn under the cable shader.
pub struct KnobScene<Message> {
    value: f32,
    lfo: f32,
    on_press: fn() -> Message,
    on_drag: fn(f32) -> Message,
    on_release: fn() -> Message,
}

impl<Message> KnobScene<Message> {
    /// `value` is the eased knob position, 0–1. `lfo` places the ring dot.
    ///
    /// The callbacks are function pointers so the scene stays `'static` and
    /// cheap to rebuild every frame.
    #[must_use]
    pub fn new(
        value: f32,
        lfo: f32,
        on_press: fn() -> Message,
        on_drag: fn(f32) -> Message,
        on_release: fn() -> Message,
    ) -> Self {
        Self {
            value: value.clamp(0.0, 1.0),
            lfo,
            on_press,
            on_drag,
            on_release,
        }
    }
}

impl<Message> canvas::Program<Message> for KnobScene<Message> {
    type State = KnobDrag;

    fn update(
        &self,
        state: &mut KnobDrag,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let anchors = anchors_for(bounds.size());
        let local = cursor.position_in(bounds);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pos = local?;
                if distance(pos, anchors.knob) <= anchors.knob_radius {
                    state.active = true;
                    state.origin_y = pos.y;
                    state.origin_value = self.value;
                    Some(Action::publish((self.on_press)()).and_capture())
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.active => {
                state.active = false;
                Some(Action::publish((self.on_release)()).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.active => {
                let pos = local?;
                let next = (state.origin_value + (state.origin_y - pos.y) / 180.0).clamp(0.0, 1.0);
                Some(Action::publish((self.on_drag)(next)).and_capture())
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &KnobDrag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.active {
            return mouse::Interaction::Grabbing;
        }
        let anchors = anchors_for(bounds.size());
        match cursor.position_in(bounds) {
            Some(pos) if distance(pos, anchors.knob) <= anchors.knob_radius => {
                mouse::Interaction::Pointer
            }
            _ => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        _state: &KnobDrag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let anchors = anchors_for(bounds.size());
        paint(&mut frame, bounds.size(), anchors, self.value, self.lfo);
        vec![frame.into_geometry()]
    }
}

fn paint(frame: &mut canvas::Frame, size: Size, anchors: Anchors, value: f32, lfo: f32) {
    frame.fill(&Path::rectangle(Point::new(0.0, 0.0), size), BG);
    let mut x = 0.0;
    while x < size.width {
        frame.stroke(
            &Path::line(Point::new(x, 0.0), Point::new(x, size.height)),
            pen(1.0, Color::from_rgba(1.0, 1.0, 1.0, 0.035)),
        );
        x += 48.0;
    }
    let mut y = 0.0;
    while y < size.height {
        frame.stroke(
            &Path::line(Point::new(0.0, y), Point::new(size.width, y)),
            pen(1.0, Color::from_rgba(1.0, 1.0, 1.0, 0.025)),
        );
        y += 48.0;
    }

    node(frame, anchors.lfo, "LFO 1", color(MAGENTA));
    node(frame, anchors.env, "ENV 1", color(AMBER));
    node(frame, anchors.filter, "FLT", color(CYAN));
    knob(frame, anchors.knob, anchors.knob_radius, value, lfo);

    label(
        frame,
        "cables give way to the cursor",
        Point::new(size.width * 0.50, size.height * 0.86),
        15.0,
        MUTED,
    );
}

fn node(frame: &mut canvas::Frame, port: Point, name: &str, tint: Color) {
    let radius = 36.0;
    let center = Point::new(port.x - radius * 0.15, port.y);
    frame.fill(
        &Path::circle(center, radius + 10.0),
        Color::from_rgba(tint.r, tint.g, tint.b, 0.08),
    );
    frame.fill(&Path::circle(center, radius), CARD);
    frame.stroke(
        &Path::circle(center, radius),
        pen(1.5, Color::from_rgba(tint.r, tint.g, tint.b, 0.85)),
    );
    frame.fill(&Path::circle(port, 6.5), tint);
    frame.stroke(
        &Path::circle(port, 6.5),
        pen(2.0, Color::from_rgba(0.0, 0.0, 0.0, 0.45)),
    );
    label(
        frame,
        name,
        Point::new(center.x, center.y + radius + 16.0),
        13.0,
        INK,
    );
}

fn knob(frame: &mut canvas::Frame, center: Point, radius: f32, value: f32, lfo: f32) {
    frame.fill(
        &Path::circle(Point::new(center.x, center.y + 8.0), radius),
        Color::from_rgba(0.0, 0.0, 0.0, 0.35),
    );
    frame.fill(
        &Path::circle(center, radius + 18.0),
        Color::from_rgba(MAGENTA[0], MAGENTA[1], MAGENTA[2], 0.07),
    );
    frame.fill(
        &Path::circle(center, radius),
        Color::from_rgb(0.16, 0.17, 0.21),
    );
    frame.stroke(
        &Path::circle(center, radius),
        pen(2.0, Color::from_rgb(0.32, 0.34, 0.40)),
    );
    frame.stroke(
        &Path::circle(center, radius * 0.72),
        pen(1.5, Color::from_rgba(0.93, 0.91, 0.87, 0.28)),
    );

    let theta = 135.0_f32.to_radians() + value * 270.0_f32.to_radians();
    let tip = Point::new(
        center.x + theta.cos() * radius * 0.58,
        center.y + theta.sin() * radius * 0.58,
    );
    frame.stroke(&Path::line(center, tip), pen(3.0, INK));
    frame.fill(&Path::circle(center, radius * 0.16), INK);

    let ring = radius + 12.0;
    frame.stroke(
        &Path::circle(center, ring),
        pen(
            2.0,
            Color::from_rgba(MAGENTA[0], MAGENTA[1], MAGENTA[2], 0.45),
        ),
    );
    let orbit = -std::f32::consts::FRAC_PI_2 + lfo.clamp(0.0, 1.0) * std::f32::consts::TAU;
    let dot = Point::new(center.x + orbit.cos() * ring, center.y + orbit.sin() * ring);
    frame.fill(&Path::circle(dot, 5.5), color(MAGENTA));

    label(
        frame,
        &format!("{:.0}", value * 100.0),
        Point::new(center.x, center.y + radius + 28.0),
        16.0,
        INK,
    );
    label(
        frame,
        "POSITION",
        Point::new(center.x, center.y + radius + 46.0),
        11.0,
        MUTED,
    );
}

fn label(frame: &mut canvas::Frame, content: &str, position: Point, size: f32, color: Color) {
    frame.fill_text(canvas::Text {
        content: content.to_owned(),
        position,
        color,
        size: size.into(),
        align_x: TextAlign::Center,
        align_y: alignment::Vertical::Center,
        ..canvas::Text::default()
    });
}

fn pen(width: f32, color: Color) -> Stroke<'static> {
    Stroke {
        width,
        style: canvas::stroke::Style::Solid(color),
        line_cap: canvas::LineCap::Round,
        ..Stroke::default()
    }
}

fn color(rgba: [f32; 4]) -> Color {
    Color::from_rgba(rgba[0], rgba[1], rgba[2], rgba[3])
}

// Silence a type check that `Renderer` / `Theme` in the draw signature match
// the canvas program defaults. Referencing them keeps a rename loud.
#[allow(dead_code)]
fn _renderer_is_the_iced_one(renderer: &Renderer, theme: &Theme) {
    let _ = (renderer, theme);
}
