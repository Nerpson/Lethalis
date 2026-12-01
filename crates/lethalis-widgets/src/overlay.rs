// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! Full-body cable overlay. The shader does not capture the pointer, so the
//! knob underneath still receives clicks; the stack only stops at a widget
//! whose interaction is not [`mouse::Interaction::None`].

use iced_baseview::mouse;
use iced_baseview::widget::shader::{self, Shader};
use iced_baseview::{Point, Rectangle};

use crate::cable::RibbonVertex;
use crate::gpu::{CableGpu, Clip, FrameUpload};
use crate::scene::{anchors_for, demo_cables};

/// Cables for one frame. Anchors are computed from the widget bounds so they
/// meet the ports the canvas draws in the same rectangle.
#[derive(Clone, Copy, Debug)]
pub struct CableOverlay {
    lfo: f32,
    age_secs: f32,
    dragging: bool,
}

impl CableOverlay {
    /// `lfo` is 0–1 and drives the main cable's brightness. `age_secs` is how
    /// long the cables have existed, for the settle sway.
    #[must_use]
    pub fn new(lfo: f32, age_secs: f32, dragging: bool) -> Self {
        Self {
            lfo,
            age_secs,
            dragging,
        }
    }

    /// The iced shader widget. It fills whatever the parent gives it.
    ///
    /// The default `Program::update` returns `None`, so pointer events fall
    /// through to the knob.
    #[must_use]
    pub fn widget<Message>(self) -> Shader<Message, Self> {
        Shader::new(self)
    }
}

impl<Message> shader::Program<Message> for CableOverlay {
    type State = ();
    type Primitive = CablePrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let anchors = anchors_for(iced_baseview::Size::new(bounds.width, bounds.height));
        let cables = demo_cables(anchors, self.lfo, self.age_secs);
        CablePrimitive {
            vertices: crate::cable::tessellate(&cables),
            dragging: self.dragging,
            cursor: cursor.position(),
        }
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        // `None` is what lets the stack pass the cursor through. Any other
        // interaction makes the cursor levitate and the knob stops tracking.
        mouse::Interaction::None
    }
}

/// Geometry for one iced draw, uploaded in `prepare`.
#[derive(Debug)]
pub struct CablePrimitive {
    vertices: Vec<RibbonVertex>,
    dragging: bool,
    cursor: Option<Point>,
}

impl shader::Pipeline for CableGpu {
    fn new(
        device: &iced_baseview::wgpu::Device,
        queue: &iced_baseview::wgpu::Queue,
        format: iced_baseview::wgpu::TextureFormat,
    ) -> Self {
        // Inherent constructor. Calling it by the concrete type keeps this
        // from recursing into the trait method.
        CableGpu::create(device, queue, format)
    }
}

impl shader::Primitive for CablePrimitive {
    type Pipeline = CableGpu;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &iced_baseview::wgpu::Device,
        queue: &iced_baseview::wgpu::Queue,
        bounds: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        pipeline.upload(
            device,
            queue,
            &FrameUpload {
                vertices: &self.vertices,
                origin: Point::new(bounds.x, bounds.y),
                scale: viewport.scale_factor(),
                cursor: self.cursor,
                dragging: self.dragging,
                target_width: viewport.physical_width(),
                target_height: viewport.physical_height(),
            },
        );
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut iced_baseview::wgpu::CommandEncoder,
        target: &iced_baseview::wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        pipeline.draw(
            encoder,
            target,
            Clip {
                x: clip_bounds.x,
                y: clip_bounds.y,
                width: clip_bounds.width,
                height: clip_bounds.height,
            },
            None,
        );
    }
}
