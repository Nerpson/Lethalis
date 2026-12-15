// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

// Cable ribbon. Positions, the cursor and the fade radii are physical pixels.
// Colour is linear. Alpha falls to zero inside the inner radius so the
// control under the cursor stays visible, then eases back by the outer radius.

struct Uniforms {
    cursor: vec2<f32>,
    radii: vec2<f32>,
    resolution: vec2<f32>,
    // x = viewport scale (already applied to positions)
    // y = 1 when the cursor is over the window
    extras: vec2<f32>,
}

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsIn {
    @location(0) position: vec2<f32>,
    @location(1) side: f32,
    @location(2) color: vec4<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) side: f32,
    @location(1) color: vec4<f32>,
    @location(2) frag_px: vec2<f32>,
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var out: VsOut;
    let width = max(u.resolution.x, 1.0);
    let height = max(u.resolution.y, 1.0);
    let ndc = vec2<f32>(
        (v.position.x / width) * 2.0 - 1.0,
        1.0 - (v.position.y / height) * 2.0,
    );
    out.clip = vec4<f32>(ndc, 0.0, 1.0);
    out.side = v.side;
    out.color = v.color;
    out.frag_px = v.position;
    return out;
}

fn smooth_unit(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = max(edge1 - edge0, 0.0001);
    let t = clamp((x - edge0) / span, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let edge = abs(in.side);
    let aa = 1.0 - smooth_unit(0.55, 1.0, edge);
    var hole = 1.0;
    if u.extras.y > 0.5 {
        let d = distance(in.frag_px, u.cursor);
        hole = smooth_unit(u.radii.x, u.radii.y, d);
    }
    let alpha = in.color.a * aa * hole;
    return vec4<f32>(in.color.rgb, alpha);
}
