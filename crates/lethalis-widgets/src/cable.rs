// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Cubic-bezier cables: gravity sag, a short settle sway, and a triangle ribbon.
//!
//! The fragment shader fades the ribbon. This module is the CPU half: geometry,
//! the same smoothstep the shader uses, and a sampled distance for hit-testing.

use iced_baseview::Point;

/// Logical pixels. The shader multiplies these by the viewport scale.
pub const FADE_INNER_LOGICAL: f32 = 24.0;
/// Logical pixels. Wider than the inner radius so the hole has a soft edge.
pub const FADE_OUTER_LOGICAL: f32 = 96.0;
/// While a knob is dragged the hole grows, so the control stays readable.
pub const DRAG_RADIUS_SCALE: f32 = 1.75;
/// Spring settle from the plan. After this, a new cable holds still.
pub const SETTLE_SECS: f32 = 0.3;
/// Segments per cable. The plan asks for 24–48.
pub const SEGMENTS: usize = 32;

/// One modulation cable in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Cable {
    /// Source port.
    pub from: Point,
    /// Target, usually a point on a modulation ring.
    pub to: Point,
    /// Straight RGBA, 0–1. Alpha is scaled by [`Cable::activity`].
    pub color: [f32; 4],
    /// Absolute modulation amount. Drives thickness.
    pub amount: f32,
    /// Source activity, 0–1. Drives brightness.
    pub activity: f32,
    /// Seconds since the cable was created. Drives the settle sway.
    pub age_secs: f32,
    /// Extra downward sag in logical pixels, on top of the default bow.
    pub sag: f32,
}

/// A ribbon vertex in logical pixels. `side` is −1 on one edge and +1 on the other.
#[derive(Clone, Copy, Debug)]
pub struct RibbonVertex {
    /// Widget-local logical position.
    pub position: [f32; 2],
    /// Signed edge coordinate used for distance anti-aliasing.
    pub side: f32,
    /// Straight RGBA.
    pub color: [f32; 4],
}

/// Physical fade radii. Logical sizes are multiplied by `scale`, then by the
/// drag growth when a knob is being edited.
#[must_use]
pub fn fade_radii(scale: f32, dragging: bool) -> (f32, f32) {
    let scale = if scale.is_finite() {
        scale.max(0.0)
    } else {
        0.0
    };
    let grow = if dragging { DRAG_RADIUS_SCALE } else { 1.0 };
    (
        FADE_INNER_LOGICAL * scale * grow,
        FADE_OUTER_LOGICAL * scale * grow,
    )
}

/// `smoothstep(inner, outer, distance)` — the shader's cursor fade.
///
/// Zero at and inside the inner radius, one at and beyond the outer radius.
#[must_use]
pub fn cursor_fade(distance: f32, inner: f32, outer: f32) -> f32 {
    smoothstep(inner, outer, distance)
}

/// Hermite smoothstep, matching the WGSL helper.
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < 1.0e-5 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Euclidean distance.
#[must_use]
pub fn distance(a: Point, b: Point) -> f32 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    (dx * dx + dy * dy).sqrt()
}

/// Point on `center`'s ring, on the side that faces `from`.
#[must_use]
pub fn ring_anchor(center: Point, radius: f32, from: Point) -> Point {
    let dx = center.x - from.x;
    let dy = center.y - from.y;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    Point::new(center.x - dx / len * radius, center.y - dy / len * radius)
}

/// Downward bow plus the creation sway. Screen Y grows downward.
#[must_use]
pub fn control_points(from: Point, to: Point, sag: f32, sway: f32) -> (Point, Point) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let c1 = Point::new(from.x + dx * 0.33, from.y + dy * 0.15 + sag + sway);
    let c2 = Point::new(
        from.x + dx * 0.66,
        from.y + dy * 0.85 + sag * 0.9 - sway * 0.35,
    );
    (c1, c2)
}

/// Sway offset in logical pixels. Zero at the start, zero again once settled.
#[must_use]
pub fn settle_sway(age_secs: f32) -> f32 {
    if !(age_secs.is_finite()) || age_secs <= 0.0 || age_secs >= SETTLE_SECS {
        return 0.0;
    }
    let env = 1.0 - age_secs / SETTLE_SECS;
    env * env * (age_secs * 18.0).sin() * 14.0
}

/// Cubic Bezier.
#[must_use]
pub fn cubic(p0: Point, p1: Point, p2: Point, p3: Point, t: f32) -> Point {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    Point::new(
        uu * u * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + tt * t * p3.x,
        uu * u * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + tt * t * p3.y,
    )
}

/// Half-width of the ribbon in logical pixels.
#[must_use]
pub fn half_width(amount: f32) -> f32 {
    2.5 + 7.5 * amount.abs().clamp(0.0, 1.5)
}

/// Minimum distance from `point` to a sampled cubic. This is the hit-test estimate.
#[must_use]
pub fn distance_to_bezier(point: Point, p0: Point, p1: Point, p2: Point, p3: Point) -> f32 {
    let mut best = f32::MAX;
    let steps = 48;
    for i in 0..=steps {
        let p = cubic(p0, p1, p2, p3, i as f32 / steps as f32);
        best = best.min(distance(point, p));
    }
    best
}

/// Tessellate every cable into a triangle list (6 vertices per segment).
#[must_use]
pub fn tessellate(cables: &[Cable]) -> Vec<RibbonVertex> {
    let mut out = Vec::with_capacity(cables.len() * SEGMENTS * 6);
    for cable in cables {
        push_cable(&mut out, cable);
    }
    out
}

fn push_cable(out: &mut Vec<RibbonVertex>, cable: &Cable) {
    let sway = settle_sway(cable.age_secs);
    let (c1, c2) = control_points(cable.from, cable.to, cable.sag, sway);
    let mut points = Vec::with_capacity(SEGMENTS + 1);
    for i in 0..=SEGMENTS {
        let t = i as f32 / SEGMENTS as f32;
        points.push(cubic(cable.from, c1, c2, cable.to, t));
    }
    let mut normals = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        let prev = points[i.saturating_sub(1)];
        let next = points[(i + 1).min(points.len() - 1)];
        normals.push(unit_normal(next.x - prev.x, next.y - prev.y));
    }
    let half = half_width(cable.amount);
    let mut color = cable.color;
    color[3] *= 0.35 + 0.65 * cable.activity.clamp(0.0, 1.0);
    let edge = |point: Point, normal: [f32; 2], side: f32| RibbonVertex {
        position: [
            point.x + normal[0] * half * side,
            point.y + normal[1] * half * side,
        ],
        side,
        color,
    };
    for i in 0..SEGMENTS {
        let l0 = edge(points[i], normals[i], -1.0);
        let r0 = edge(points[i], normals[i], 1.0);
        let l1 = edge(points[i + 1], normals[i + 1], -1.0);
        let r1 = edge(points[i + 1], normals[i + 1], 1.0);
        out.extend([l0, r0, l1, r0, r1, l1]);
    }
}

fn unit_normal(dx: f32, dy: f32) -> [f32; 2] {
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0e-4 {
        [0.0, 1.0]
    } else {
        [-dy / len, dx / len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horizontal() -> Cable {
        Cable {
            from: Point::new(0.0, 100.0),
            to: Point::new(200.0, 100.0),
            color: [1.0, 0.0, 0.4, 1.0],
            amount: 0.5,
            activity: 1.0,
            age_secs: 1.0,
            sag: 40.0,
        }
    }

    #[test]
    fn fade_radii_follow_scale_and_grow_while_dragging() {
        assert_eq!(fade_radii(1.0, false), (24.0, 96.0));
        assert_eq!(fade_radii(1.5, false), (36.0, 144.0));
        assert_eq!(fade_radii(2.0, false), (48.0, 192.0));
        let (inner, outer) = fade_radii(1.0, true);
        assert!((inner - 42.0).abs() < 1.0e-4);
        assert!((outer - 168.0).abs() < 1.0e-4);
        assert_eq!(fade_radii(0.0, false), (0.0, 0.0));
        assert_eq!(cursor_fade(0.0, 24.0, 96.0), 0.0);
        assert_eq!(cursor_fade(24.0, 24.0, 96.0), 0.0);
        assert!((cursor_fade(60.0, 24.0, 96.0) - 0.5).abs() < 1.0e-5);
        assert_eq!(cursor_fade(96.0, 24.0, 96.0), 1.0);
        assert_eq!(cursor_fade(200.0, 24.0, 96.0), 1.0);
    }

    #[test]
    fn bezier_hits_its_endpoints_and_sags_downward() {
        let cable = horizontal();
        let (c1, c2) = control_points(cable.from, cable.to, cable.sag, 0.0);
        let start = cubic(cable.from, c1, c2, cable.to, 0.0);
        let end = cubic(cable.from, c1, c2, cable.to, 1.0);
        let mid = cubic(cable.from, c1, c2, cable.to, 0.5);
        assert!(distance(start, cable.from) < 1.0e-3);
        assert!(distance(end, cable.to) < 1.0e-3);
        assert!(mid.y > cable.from.y + cable.sag * 0.5);
        assert!(c1.y > cable.from.y);
        assert!(c2.y > cable.to.y);
    }

    #[test]
    fn settle_sway_is_gone_once_the_cable_has_settled() {
        assert_eq!(settle_sway(0.0), 0.0);
        assert_eq!(settle_sway(SETTLE_SECS), 0.0);
        assert_eq!(settle_sway(2.0), 0.0);
        assert!(settle_sway(0.12).abs() > 1.0);
    }

    #[test]
    fn ribbon_has_the_planned_segment_count_and_stays_on_the_curve() {
        let mut cable = horizontal();
        cable.sag = 0.0;
        let verts = tessellate(&[cable]);
        assert_eq!(verts.len(), SEGMENTS * 6);
        let half = half_width(cable.amount);
        let start = Point::new(verts[0].position[0], verts[0].position[1]);
        assert!((distance(start, cable.from) - half).abs() < 0.6);
        let (c1, c2) = control_points(cable.from, cable.to, 0.0, 0.0);
        let mid = Point::new(100.0, 100.0);
        assert!(distance_to_bezier(mid, cable.from, c1, c2, cable.to) < 1.5);
        let far = Point::new(100.0, 400.0);
        assert!(distance_to_bezier(far, cable.from, c1, c2, cable.to) > 40.0);
    }

    #[test]
    fn two_hundred_cables_tessellate_quickly() {
        let cable = horizontal();
        let cables = vec![cable; 200];
        let started = std::time::Instant::now();
        let verts = tessellate(&cables);
        assert!(started.elapsed() < std::time::Duration::from_millis(100));
        assert_eq!(verts.len(), 200 * SEGMENTS * 6);
    }

    #[test]
    fn ring_anchor_faces_the_source() {
        let center = Point::new(100.0, 100.0);
        let from = Point::new(0.0, 100.0);
        let anchor = ring_anchor(center, 20.0, from);
        assert!((anchor.x - 80.0).abs() < 1.0e-3);
        assert!((anchor.y - 100.0).abs() < 1.0e-3);
        assert!((distance(anchor, center) - 20.0).abs() < 1.0e-3);
    }
}
