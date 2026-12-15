// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The cable's wgpu pipeline, shared by every iced shader primitive.

use iced_wgpu::core::{Point, Rectangle};
use iced_wgpu::graphics::Viewport;
use iced_wgpu::primitive::{Pipeline, Primitive};
use iced_wgpu::wgpu;
use iced_wgpu::wgpu::util::DeviceExt;

use crate::cable::{FADE_INNER, FADE_OUTER, RibbonVertex, linear_colour};

const SHADER: &str = include_str!("cables.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuVertex {
    position: [f32; 2],
    side: f32,
    _pad: f32,
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    cursor: [f32; 2],
    radii: [f32; 2],
    resolution: [f32; 2],
    extras: [f32; 2],
}

/// Ribbon geometry for one iced draw.
///
/// Produced by [`Cable`](crate::Cable)'s shader program. The vertices are
/// logical pixels; the pipeline scales them when it uploads.
#[derive(Clone, Debug)]
pub struct CablePrimitive {
    pub(crate) vertices: Vec<RibbonVertex>,
    pub(crate) cursor: Option<Point>,
}

/// Shared wgpu state for every [`CablePrimitive`].
pub struct CablePipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    vertices: wgpu::Buffer,
    vertex_capacity: u64,
    vertex_count: u32,
    target_width: u32,
    target_height: u32,
}

impl Pipeline for CablePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lethalis-cables"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lethalis-cable-uniforms"),
            size: u64::try_from(std::mem::size_of::<Uniforms>()).unwrap_or(0),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lethalis-cable-bind-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lethalis-cable-bind-group"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lethalis-cable-layout"),
            bind_group_layouts: &[&bind_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lethalis-cables"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout()],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..wgpu::PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview: None,
            cache: None,
        });
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lethalis-cable-vertices"),
            size: u64::try_from(std::mem::size_of::<GpuVertex>()).unwrap_or(1) * 3,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bind_group,
            uniforms,
            vertices,
            vertex_capacity: u64::try_from(std::mem::size_of::<GpuVertex>()).unwrap_or(1) * 3,
            vertex_count: 0,
            target_width: 0,
            target_height: 0,
        }
    }
}

impl CablePipeline {
    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        primitive: &CablePrimitive,
        viewport: &Viewport,
    ) {
        let width = viewport.physical_width();
        let height = viewport.physical_height();
        let scale = viewport.scale_factor();
        self.target_width = width;
        self.target_height = height;
        if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
            self.vertex_count = 0;
            return;
        }
        let cursor = primitive
            .cursor
            .map(|point| [point.x * scale, point.y * scale]);
        let uniforms = Uniforms {
            cursor: cursor.unwrap_or([0.0, 0.0]),
            radii: [FADE_INNER * scale, FADE_OUTER * scale],
            resolution: [as_f32(width), as_f32(height)],
            extras: [scale, if cursor.is_some() { 1.0 } else { 0.0 }],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let gpu_verts: Vec<GpuVertex> = primitive
            .vertices
            .iter()
            .map(|vertex| GpuVertex {
                position: [vertex.position[0] * scale, vertex.position[1] * scale],
                side: vertex.side,
                _pad: 0.0,
                color: linear_colour(vertex.color),
            })
            .collect();
        self.vertex_count = u32::try_from(gpu_verts.len()).unwrap_or(0);
        if gpu_verts.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(&gpu_verts);
        let needed = u64::try_from(bytes.len()).unwrap_or(0);
        if needed > self.vertex_capacity {
            self.vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("lethalis-cable-vertices"),
                contents: bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            self.vertex_capacity = needed;
        } else {
            queue.write_buffer(&self.vertices, 0, bytes);
        }
    }
}

impl Primitive for CablePrimitive {
    type Pipeline = CablePipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        pipeline.upload(device, queue, self, viewport);
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        if pipeline.vertex_count == 0 || pipeline.target_width == 0 || pipeline.target_height == 0 {
            return;
        }
        let Some((x, y, width, height)) =
            clip_rect(clip_bounds, pipeline.target_width, pipeline.target_height)
        else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lethalis-cables"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(
            0.0,
            0.0,
            as_f32(pipeline.target_width),
            as_f32(pipeline.target_height),
            0.0,
            1.0,
        );
        pass.set_scissor_rect(x, y, width, height);
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.bind_group, &[]);
        pass.set_vertex_buffer(0, pipeline.vertices.slice(..));
        pass.draw(0..pipeline.vertex_count, 0..1);
    }
}

fn as_f32(value: u32) -> f32 {
    // Frame sizes used here are far below 2^24, so the conversion is exact.
    #[allow(clippy::cast_precision_loss)]
    {
        value as f32
    }
}

fn clip_rect(
    clip: &Rectangle<u32>,
    max_width: u32,
    max_height: u32,
) -> Option<(u32, u32, u32, u32)> {
    if clip.width == 0 || clip.height == 0 || clip.x >= max_width || clip.y >= max_height {
        return None;
    }
    let width = clip.width.min(max_width - clip.x);
    let height = clip.height.min(max_height - clip.y);
    (width > 0 && height > 0).then_some((clip.x, clip.y, width, height))
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: u64::try_from(std::mem::size_of::<GpuVertex>()).unwrap_or(0),
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
        ],
    }
}
