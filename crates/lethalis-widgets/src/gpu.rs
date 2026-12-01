// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Nicolas Jullien and the Lethalis contributors

//! wgpu cable pipeline shared by the iced shader widget and the headless probe.
//!
//! The probe requests `force_fallback_adapter`, so the fade test runs on a
//! software adapter (lavapipe on this Linux VM) with no window.

use std::fmt;

use iced_baseview::wgpu::util::DeviceExt;
use iced_baseview::Point;

use crate::cable::{self, fade_radii, RibbonVertex};

const SHADER: &str = include_str!("cables.wgsl");

/// GPU vertex. Positions are physical pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuVertex {
    /// Physical pixel position.
    pub position: [f32; 2],
    /// Signed ribbon edge, −1 to +1.
    pub side: f32,
    /// Padding so `color` stays 16-byte aligned in the vertex buffer.
    pub _pad: f32,
    /// Straight RGBA.
    pub color: [f32; 4],
}

/// Uniforms mirrored by `cables.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    cursor: [f32; 2],
    radii: [f32; 2],
    resolution: [f32; 2],
    extras: [f32; 2],
}

/// What one frame uploads.
pub struct FrameUpload<'a> {
    /// Widget-local logical vertices.
    pub vertices: &'a [RibbonVertex],
    /// Widget origin in window logical pixels.
    pub origin: Point,
    /// Viewport scale. Logical pixels times this are physical pixels.
    pub scale: f32,
    /// Cursor in window logical pixels. `None` when it has left the window.
    pub cursor: Option<Point>,
    /// Grows the fade hole while a knob is dragged.
    pub dragging: bool,
    /// Surface width in physical pixels.
    pub target_width: u32,
    /// Surface height in physical pixels.
    pub target_height: u32,
}

/// The cable render pipeline. One instance is shared by every cable primitive.
#[derive(Debug)]
pub struct CableGpu {
    pipeline: iced_baseview::wgpu::RenderPipeline,
    bind_group: iced_baseview::wgpu::BindGroup,
    uniforms: iced_baseview::wgpu::Buffer,
    vertices: iced_baseview::wgpu::Buffer,
    vertex_capacity: u64,
    vertex_count: u32,
    target_width: u32,
    target_height: u32,
}

impl CableGpu {
    /// Build the pipeline for `format`. `queue` is unused; iced's trait passes it.
    #[must_use]
    pub fn create(
        device: &iced_baseview::wgpu::Device,
        _queue: &iced_baseview::wgpu::Queue,
        format: iced_baseview::wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(iced_baseview::wgpu::ShaderModuleDescriptor {
            label: Some("lethalis-cables"),
            source: iced_baseview::wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniforms = device.create_buffer(&iced_baseview::wgpu::BufferDescriptor {
            label: Some("lethalis-cable-uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: iced_baseview::wgpu::BufferUsages::UNIFORM
                | iced_baseview::wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_layout =
            device.create_bind_group_layout(&iced_baseview::wgpu::BindGroupLayoutDescriptor {
                label: Some("lethalis-cable-bind-layout"),
                entries: &[iced_baseview::wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: iced_baseview::wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: iced_baseview::wgpu::BindingType::Buffer {
                        ty: iced_baseview::wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
        let bind_group = device.create_bind_group(&iced_baseview::wgpu::BindGroupDescriptor {
            label: Some("lethalis-cable-bind-group"),
            layout: &bind_layout,
            entries: &[iced_baseview::wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let layout =
            device.create_pipeline_layout(&iced_baseview::wgpu::PipelineLayoutDescriptor {
                label: Some("lethalis-cable-layout"),
                bind_group_layouts: &[&bind_layout],
                push_constant_ranges: &[],
            });
        let pipeline =
            device.create_render_pipeline(&iced_baseview::wgpu::RenderPipelineDescriptor {
                label: Some("lethalis-cables"),
                layout: Some(&layout),
                vertex: iced_baseview::wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    buffers: &[vertex_layout()],
                    compilation_options: iced_baseview::wgpu::PipelineCompilationOptions::default(),
                },
                primitive: iced_baseview::wgpu::PrimitiveState {
                    topology: iced_baseview::wgpu::PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: iced_baseview::wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: iced_baseview::wgpu::PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: iced_baseview::wgpu::MultisampleState::default(),
                fragment: Some(iced_baseview::wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    targets: &[Some(iced_baseview::wgpu::ColorTargetState {
                        format,
                        blend: Some(iced_baseview::wgpu::BlendState {
                            color: iced_baseview::wgpu::BlendComponent {
                                src_factor: iced_baseview::wgpu::BlendFactor::SrcAlpha,
                                dst_factor: iced_baseview::wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: iced_baseview::wgpu::BlendOperation::Add,
                            },
                            alpha: iced_baseview::wgpu::BlendComponent {
                                src_factor: iced_baseview::wgpu::BlendFactor::One,
                                dst_factor: iced_baseview::wgpu::BlendFactor::One,
                                operation: iced_baseview::wgpu::BlendOperation::Max,
                            },
                        }),
                        write_mask: iced_baseview::wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: iced_baseview::wgpu::PipelineCompilationOptions::default(),
                }),
                multiview: None,
                cache: None,
            });
        let vertices = device.create_buffer(&iced_baseview::wgpu::BufferDescriptor {
            label: Some("lethalis-cable-vertices"),
            size: std::mem::size_of::<GpuVertex>() as u64 * 3,
            usage: iced_baseview::wgpu::BufferUsages::VERTEX
                | iced_baseview::wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            bind_group,
            uniforms,
            vertices,
            vertex_capacity: std::mem::size_of::<GpuVertex>() as u64 * 3,
            vertex_count: 0,
            target_width: 0,
            target_height: 0,
        }
    }

    /// Upload one frame. A zero-sized target draws nothing.
    pub fn upload(
        &mut self,
        device: &iced_baseview::wgpu::Device,
        queue: &iced_baseview::wgpu::Queue,
        frame: &FrameUpload<'_>,
    ) {
        self.target_width = frame.target_width;
        self.target_height = frame.target_height;
        if frame.target_width == 0
            || frame.target_height == 0
            || !frame.scale.is_finite()
            || frame.scale <= 0.0
        {
            self.vertex_count = 0;
            return;
        }
        let (inner, outer) = fade_radii(frame.scale, frame.dragging);
        let cursor = frame.cursor.map(|p| [p.x * frame.scale, p.y * frame.scale]);
        let uniforms = Uniforms {
            cursor: cursor.unwrap_or([0.0, 0.0]),
            radii: [inner, outer],
            resolution: [frame.target_width as f32, frame.target_height as f32],
            extras: [frame.scale, if cursor.is_some() { 1.0 } else { 0.0 }],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let gpu_verts: Vec<GpuVertex> = frame
            .vertices
            .iter()
            .map(|v| GpuVertex {
                position: [
                    (v.position[0] + frame.origin.x) * frame.scale,
                    (v.position[1] + frame.origin.y) * frame.scale,
                ],
                side: v.side,
                _pad: 0.0,
                color: v.color,
            })
            .collect();
        self.vertex_count = u32::try_from(gpu_verts.len()).unwrap_or(u32::MAX);
        if gpu_verts.is_empty() {
            return;
        }
        let bytes = bytemuck::cast_slice(&gpu_verts);
        let needed = bytes.len() as u64;
        if needed > self.vertex_capacity {
            self.vertices =
                device.create_buffer_init(&iced_baseview::wgpu::util::BufferInitDescriptor {
                    label: Some("lethalis-cable-vertices"),
                    contents: bytes,
                    usage: iced_baseview::wgpu::BufferUsages::VERTEX
                        | iced_baseview::wgpu::BufferUsages::COPY_DST,
                });
            self.vertex_capacity = needed;
        } else {
            queue.write_buffer(&self.vertices, 0, bytes);
        }
    }

    /// Draw into `target`. `clip` is the physical scissor, usually the widget.
    pub fn draw(
        &self,
        encoder: &mut iced_baseview::wgpu::CommandEncoder,
        target: &iced_baseview::wgpu::TextureView,
        clip: Clip,
        clear: Option<iced_baseview::wgpu::Color>,
    ) {
        if self.vertex_count == 0 || self.target_width == 0 || self.target_height == 0 {
            return;
        }
        let Some((sx, sy, sw, sh)) = clip.clamp(self.target_width, self.target_height) else {
            return;
        };
        let load = match clear {
            Some(color) => iced_baseview::wgpu::LoadOp::Clear(color),
            None => iced_baseview::wgpu::LoadOp::Load,
        };
        let mut pass = encoder.begin_render_pass(&iced_baseview::wgpu::RenderPassDescriptor {
            label: Some("lethalis-cables"),
            color_attachments: &[Some(iced_baseview::wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: iced_baseview::wgpu::Operations {
                    load,
                    store: iced_baseview::wgpu::StoreOp::Store,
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
            self.target_width as f32,
            self.target_height as f32,
            0.0,
            1.0,
        );
        pass.set_scissor_rect(sx, sy, sw, sh);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.vertex_count, 0..1);
    }
}

fn vertex_layout() -> iced_baseview::wgpu::VertexBufferLayout<'static> {
    iced_baseview::wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<GpuVertex>() as u64,
        step_mode: iced_baseview::wgpu::VertexStepMode::Vertex,
        attributes: &[
            iced_baseview::wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: iced_baseview::wgpu::VertexFormat::Float32x2,
            },
            iced_baseview::wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: iced_baseview::wgpu::VertexFormat::Float32,
            },
            iced_baseview::wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: iced_baseview::wgpu::VertexFormat::Float32x4,
            },
        ],
    }
}

/// Physical scissor rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Clip {
    /// Left edge.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

impl Clip {
    fn clamp(self, max_w: u32, max_h: u32) -> Option<(u32, u32, u32, u32)> {
        if self.width == 0 || self.height == 0 || max_w == 0 || max_h == 0 {
            return None;
        }
        if self.x >= max_w || self.y >= max_h {
            return None;
        }
        let width = self.width.min(max_w - self.x);
        let height = self.height.min(max_h - self.y);
        if width == 0 || height == 0 {
            None
        } else {
            Some((self.x, self.y, width, height))
        }
    }
}

/// Why a headless probe did not produce an image.
#[derive(Debug)]
pub enum ProbeError {
    /// The parent or the requested image has no pixels.
    ZeroSize,
    /// No software adapter was available.
    Adapter(String),
    /// The device or the shader failed to come up.
    Device(String),
    /// Reading the texture back failed.
    Readback(String),
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroSize => write!(f, "refusing a zero-sized render target"),
            Self::Adapter(msg) => write!(f, "software adapter: {msg}"),
            Self::Device(msg) => write!(f, "device: {msg}"),
            Self::Readback(msg) => write!(f, "readback: {msg}"),
        }
    }
}

/// One headless frame.
#[derive(Clone, Debug)]
pub struct FadeImage {
    /// Physical width.
    pub width: u32,
    /// Physical height.
    pub height: u32,
    /// Row stride in the readback buffer. Rows are padded to the copy alignment.
    pub padded_bytes_per_row: u32,
    /// RGBA8 bytes, tightly padded per [`Self::padded_bytes_per_row`].
    pub rgba: Vec<u8>,
    /// Adapter name, for the spike notes.
    pub adapter_name: String,
    /// `DeviceType` debug string. The probe requires `Cpu`.
    pub device_type: String,
    /// Backend debug string.
    pub backend: String,
}

impl FadeImage {
    /// Pixel at `x`, `y`, or `None` when the coordinate is outside the image.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y * self.padded_bytes_per_row + x * 4) as usize;
        self.rgba.get(i..i + 4).map(|p| [p[0], p[1], p[2], p[3]])
    }
}

/// A scene the probe can draw. Cable positions are logical pixels of this image.
#[derive(Clone, Debug)]
pub struct ProbeScene {
    /// Output width in physical pixels.
    pub physical_width: u32,
    /// Output height in physical pixels.
    pub physical_height: u32,
    /// Logical-to-physical scale. `1.5` is 150%.
    pub scale: f32,
    /// Cursor in physical pixels. `None` disables the hole.
    pub cursor_physical: Option<[f32; 2]>,
    /// Grows the fade radii.
    pub dragging: bool,
    /// Cables in logical pixels.
    pub cables: Vec<cable::Cable>,
}

/// Describe the default adapter and the forced software adapter.
///
/// Used at startup so the spike log records what the window is likely to use.
#[must_use]
pub fn adapter_report() -> String {
    let instance = new_instance();
    let mut lines = Vec::new();
    for (label, force) in [("default", false), ("software", true)] {
        match pollster::block_on(instance.request_adapter(
            &iced_baseview::wgpu::RequestAdapterOptions {
                power_preference: iced_baseview::wgpu::PowerPreference::None,
                compatible_surface: None,
                force_fallback_adapter: force,
            },
        )) {
            Ok(adapter) => {
                let info = adapter.get_info();
                lines.push(format!(
                    "{label}: {} type={:?} backend={:?}",
                    info.name, info.device_type, info.backend
                ));
            }
            Err(err) => lines.push(format!("{label}: unavailable ({err})")),
        }
    }
    lines.join("\n")
}

/// Render `scene` on a software adapter and read the pixels back.
///
/// # Errors
///
/// Returns [`ProbeError::ZeroSize`] for a 0×0 target, or an adapter/device
/// error when no CPU adapter can be created.
pub fn render_fade_probe(scene: &ProbeScene) -> Result<FadeImage, ProbeError> {
    if scene.physical_width == 0 || scene.physical_height == 0 {
        return Err(ProbeError::ZeroSize);
    }
    if !scene.scale.is_finite() || scene.scale <= 0.0 {
        return Err(ProbeError::ZeroSize);
    }
    let gpu = SoftwareGpu::open()?;
    gpu.render(scene)
}

struct SoftwareGpu {
    device: iced_baseview::wgpu::Device,
    queue: iced_baseview::wgpu::Queue,
    adapter_name: String,
    device_type: String,
    backend: String,
}

impl SoftwareGpu {
    fn open() -> Result<Self, ProbeError> {
        let instance = new_instance();
        let adapter = pollster::block_on(instance.request_adapter(
            &iced_baseview::wgpu::RequestAdapterOptions {
                power_preference: iced_baseview::wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            },
        ))
        .map_err(|err| ProbeError::Adapter(err.to_string()))?;
        let info = adapter.get_info();
        if info.device_type != iced_baseview::wgpu::DeviceType::Cpu {
            return Err(ProbeError::Adapter(format!(
                "force_fallback_adapter returned {} ({:?}), not a CPU adapter",
                info.name, info.device_type
            )));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(
            &iced_baseview::wgpu::DeviceDescriptor {
                label: Some("lethalis-cable-probe"),
                required_features: iced_baseview::wgpu::Features::empty(),
                required_limits: iced_baseview::wgpu::Limits::default(),
                experimental_features: iced_baseview::wgpu::ExperimentalFeatures::disabled(),
                memory_hints: iced_baseview::wgpu::MemoryHints::MemoryUsage,
                trace: iced_baseview::wgpu::Trace::Off,
            },
        ))
        .map_err(|err| ProbeError::Device(err.to_string()))?;
        Ok(Self {
            device,
            queue,
            adapter_name: info.name,
            device_type: format!("{:?}", info.device_type),
            backend: format!("{:?}", info.backend),
        })
    }

    fn render(&self, scene: &ProbeScene) -> Result<FadeImage, ProbeError> {
        let width = scene.physical_width;
        let height = scene.physical_height;
        let logical = cable::tessellate(&scene.cables);
        // The probe's cursor is already physical. `upload` multiplies a logical
        // cursor by scale, so convert back for this call.
        let cursor = scene
            .cursor_physical
            .map(|p| Point::new(p[0] / scene.scale, p[1] / scene.scale));
        let mut pipeline = CableGpu::create(
            &self.device,
            &self.queue,
            iced_baseview::wgpu::TextureFormat::Rgba8Unorm,
        );
        pipeline.upload(
            &self.device,
            &self.queue,
            &FrameUpload {
                vertices: &logical,
                origin: Point::new(0.0, 0.0),
                scale: scene.scale,
                cursor,
                dragging: scene.dragging,
                target_width: width,
                target_height: height,
            },
        );
        let texture = self
            .device
            .create_texture(&iced_baseview::wgpu::TextureDescriptor {
                label: Some("lethalis-cable-probe-target"),
                size: iced_baseview::wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: iced_baseview::wgpu::TextureDimension::D2,
                format: iced_baseview::wgpu::TextureFormat::Rgba8Unorm,
                usage: iced_baseview::wgpu::TextureUsages::RENDER_ATTACHMENT
                    | iced_baseview::wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
        let view = texture.create_view(&iced_baseview::wgpu::TextureViewDescriptor::default());
        let padded = padded_bytes_per_row(width);
        let buffer = self
            .device
            .create_buffer(&iced_baseview::wgpu::BufferDescriptor {
                label: Some("lethalis-cable-probe-readback"),
                size: u64::from(padded) * u64::from(height),
                usage: iced_baseview::wgpu::BufferUsages::COPY_DST
                    | iced_baseview::wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
        let mut encoder =
            self.device
                .create_command_encoder(&iced_baseview::wgpu::CommandEncoderDescriptor {
                    label: Some("lethalis-cable-probe"),
                });
        let background = iced_baseview::wgpu::Color {
            r: f64::from(PROBE_BG[0]) / 255.0,
            g: f64::from(PROBE_BG[1]) / 255.0,
            b: f64::from(PROBE_BG[2]) / 255.0,
            a: 1.0,
        };
        pipeline.draw(
            &mut encoder,
            &view,
            Clip {
                x: 0,
                y: 0,
                width,
                height,
            },
            Some(background),
        );
        encoder.copy_texture_to_buffer(
            iced_baseview::wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: iced_baseview::wgpu::Origin3d::ZERO,
                aspect: iced_baseview::wgpu::TextureAspect::All,
            },
            iced_baseview::wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: iced_baseview::wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            iced_baseview::wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(iced_baseview::wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(iced_baseview::wgpu::PollType::wait_indefinitely())
            .map_err(|err| ProbeError::Readback(err.to_string()))?;
        receiver
            .recv()
            .map_err(|err| ProbeError::Readback(err.to_string()))?
            .map_err(|err| ProbeError::Readback(err.to_string()))?;
        let mapped = slice.get_mapped_range();
        let rgba = mapped.to_vec();
        drop(mapped);
        buffer.unmap();
        Ok(FadeImage {
            width,
            height,
            padded_bytes_per_row: padded,
            rgba,
            adapter_name: self.adapter_name.clone(),
            device_type: self.device_type.clone(),
            backend: self.backend.clone(),
        })
    }
}

/// Background the probe clears to. Tests compare against this.
pub const PROBE_BG: [u8; 3] = [16, 18, 24];

fn padded_bytes_per_row(width: u32) -> u32 {
    let unpadded = width * 4;
    let align = iced_baseview::wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

fn new_instance() -> iced_baseview::wgpu::Instance {
    iced_baseview::wgpu::Instance::new(&iced_baseview::wgpu::InstanceDescriptor {
        backends: iced_baseview::wgpu::Backends::VULKAN | iced_baseview::wgpu::Backends::GL,
        ..iced_baseview::wgpu::InstanceDescriptor::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable::{cursor_fade, fade_radii, Cable};

    fn straight(scale: f32) -> ProbeScene {
        let width = 480;
        let height = 240;
        let logical_w = width as f32 / scale;
        let logical_h = height as f32 / scale;
        let y = logical_h * 0.5;
        ProbeScene {
            physical_width: width,
            physical_height: height,
            scale,
            cursor_physical: Some([width as f32 * 0.5, height as f32 * 0.5]),
            dragging: false,
            cables: vec![Cable {
                from: Point::new(8.0, y),
                to: Point::new(logical_w - 8.0, y),
                color: [200.0 / 255.0, 40.0 / 255.0, 160.0 / 255.0, 1.0],
                amount: 1.0,
                activity: 1.0,
                age_secs: 1.0,
                sag: 0.0,
            }],
        }
    }

    fn near(actual: [u8; 4], expected: [u8; 3], tol: i32) -> bool {
        (0..3).all(|i| (i32::from(actual[i]) - i32::from(expected[i])).abs() <= tol)
    }

    fn blended(fade: f32) -> [u8; 3] {
        let src = [200.0, 40.0, 160.0];
        let dst = [
            f32::from(PROBE_BG[0]),
            f32::from(PROBE_BG[1]),
            f32::from(PROBE_BG[2]),
        ];
        let mut out = [0; 3];
        for i in 0..3 {
            out[i] = (src[i] * fade + dst[i] * (1.0 - fade)).round() as u8;
        }
        out
    }

    #[test]
    fn zero_size_is_rejected_without_a_device() {
        let scene = ProbeScene {
            physical_width: 0,
            physical_height: 40,
            scale: 1.0,
            cursor_physical: None,
            dragging: false,
            cables: vec![],
        };
        match render_fade_probe(&scene) {
            Err(ProbeError::ZeroSize) => {}
            other => panic!("expected ZeroSize, got {other:?}"),
        }
    }

    #[test]
    fn software_adapter_fades_the_cable_around_the_cursor() {
        let scale1 = render_fade_probe(&straight(1.0)).expect("scale 1 probe");
        assert_eq!(scale1.device_type, "Cpu", "adapter {}", scale1.adapter_name);
        assert!(!scale1.adapter_name.is_empty());
        eprintln!(
            "software adapter: {} type={} backend={}",
            scale1.adapter_name, scale1.device_type, scale1.backend
        );

        let center = scale1.pixel(240, 120).unwrap();
        let mid = scale1.pixel(300, 120).unwrap();
        let far = scale1.pixel(420, 120).unwrap();
        let corner = scale1.pixel(2, 2).unwrap();
        let (inner, outer) = fade_radii(1.0, false);
        let mid_fade = cursor_fade(60.0, inner, outer);
        assert!(
            near(center, PROBE_BG, 4),
            "cursor pixel {center:?} should be the background"
        );
        assert!(
            near(mid, blended(mid_fade), 8),
            "mid pixel {mid:?} fade {mid_fade} expected {:?}",
            blended(mid_fade)
        );
        assert!(
            near(far, blended(1.0), 8),
            "far pixel {far:?} should be the cable"
        );
        assert!(near(corner, PROBE_BG, 2), "corner {corner:?}");

        let scale2 = render_fade_probe(&straight(2.0)).expect("scale 2 probe");
        let mid2 = scale2.pixel(300, 120).unwrap();
        let (inner2, outer2) = fade_radii(2.0, false);
        let fade2 = cursor_fade(60.0, inner2, outer2);
        assert!(
            fade2 < mid_fade,
            "a 60 px hole must be wider at 200% ({fade2} vs {mid_fade})"
        );
        assert!(
            near(mid2, blended(fade2), 12),
            "scale-2 pixel {mid2:?} fade {fade2} expected {:?}",
            blended(fade2)
        );
        assert!(
            i32::from(mid2[0]) + 20 < i32::from(mid[0]),
            "200% should hide more cable at 60 px ({mid2:?} vs {mid:?})"
        );
    }
}
