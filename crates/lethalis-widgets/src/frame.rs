// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! One iced frame, drawn with no window.
//!
//! The frame is physical pixels on wgpu's software adapter (lavapipe on
//! Linux, WARP on Windows). A target with a zero side is refused before a
//! device is created. The renderer is given iced's system font; Inter is
//! not bundled here.
//!
//! iced's headless constructor requests a non-fallback adapter, so lavapipe
//! and WARP are skipped. This module requests the fallback adapter itself
//! and builds `iced_wgpu`'s renderer through its public engine constructor.

use std::fmt;

use iced_wgpu::core::Renderer as _;

/// Physical size of one headless frame, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameSize {
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
}

impl FrameSize {
    /// A target no renderer can allocate.
    ///
    /// True when `width` or `height` is zero.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_widgets::FrameSize;
    ///
    /// assert!(FrameSize { width: 0, height: 0 }.is_empty());
    /// assert!(FrameSize { width: 0, height: 16 }.is_empty());
    /// assert!(!FrameSize { width: 50, height: 30 }.is_empty());
    /// ```
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }
}

/// sRGB clear colour for a headless frame.
///
/// Components are in `0.0..=1.0`. The stored frame is 8-bit RGBA, so
/// [`ClearColour::to_rgba8`] is what a pixel test compares against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClearColour {
    /// Red, `0.0..=1.0`.
    pub red: f32,
    /// Green, `0.0..=1.0`.
    pub green: f32,
    /// Blue, `0.0..=1.0`.
    pub blue: f32,
    /// Alpha, `0.0..=1.0`. `1.0` is opaque.
    pub alpha: f32,
}

impl ClearColour {
    /// An sRGB colour from components in `0.0..=1.0`.
    #[must_use]
    pub const fn rgba(red: f32, green: f32, blue: f32, alpha: f32) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// 8-bit sRGB channels, rounded.
    ///
    /// Values outside `0.0..=1.0` are clamped.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_widgets::ClearColour;
    ///
    /// assert_eq!(
    ///     ClearColour::rgba(1.0, 1.0, 1.0, 1.0).to_rgba8(),
    ///     [255, 255, 255, 255]
    /// );
    /// ```
    #[must_use]
    pub fn to_rgba8(self) -> [u8; 4] {
        [
            byte(self.red),
            byte(self.green),
            byte(self.blue),
            byte(self.alpha),
        ]
    }

    fn iced(self) -> iced_wgpu::core::Color {
        iced_wgpu::core::Color {
            r: self.red,
            g: self.green,
            b: self.blue,
            a: self.alpha,
        }
    }
}

/// `u32` fits in `usize` on every target this workspace builds.
fn u32_len(value: u32) -> usize {
    usize::try_from(value).expect("u32 fits in usize")
}

fn byte(component: f32) -> u8 {
    let scaled = component.clamp(0.0, 1.0) * 255.0;
    let rounded = scaled.round();
    if !rounded.is_finite() || rounded <= 0.0 {
        return 0;
    }
    if rounded >= 255.0 {
        return 255;
    }
    // `rounded` is in `1.0..=254.0`, so the integer fits in `u8`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        rounded as u8
    }
}

/// The wgpu adapter that drew a [`Frame`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    /// Adapter name reported by wgpu.
    ///
    /// On Linux the software adapter's name contains `llvmpipe`.
    pub name: String,
    /// Whether wgpu reported a CPU device.
    ///
    /// That is the software adapter: lavapipe on Linux, WARP on Windows.
    pub software: bool,
}

/// One drawn frame.
///
/// `pixels` is straight RGBA8, row-major, top-left origin, with no row
/// padding. Its length is `width * height * 4`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Physical width in pixels.
    pub width: u32,
    /// Physical height in pixels.
    pub height: u32,
    /// Straight RGBA8 pixels.
    pub pixels: Vec<u8>,
    /// Adapter that produced `pixels`.
    pub adapter: Adapter,
}

impl Frame {
    /// The pixel at `(x, y)`, or `None` when the point is outside the frame
    /// or the buffer is shorter than the size claims.
    ///
    /// # Examples
    ///
    /// ```
    /// use lethalis_widgets::{Adapter, Frame};
    ///
    /// let frame = Frame {
    ///     width: 1,
    ///     height: 1,
    ///     pixels: vec![1, 2, 3, 4],
    ///     adapter: Adapter {
    ///         name: "example".to_owned(),
    ///         software: true,
    ///     },
    /// };
    /// assert_eq!(frame.pixel(0, 0), Some([1, 2, 3, 4]));
    /// assert_eq!(frame.pixel(1, 0), None);
    /// ```
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let row = u32_len(y) * u32_len(self.width) * 4;
        let start = row + u32_len(x) * 4;
        let bytes = self.pixels.get(start..start + 4)?;
        Some([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

/// Why [`draw_frame`] did not return a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// `width` or `height` is zero.
    ///
    /// Returned before a wgpu device is created.
    EmptyTarget {
        /// Requested width in physical pixels.
        width: u32,
        /// Requested height in physical pixels.
        height: u32,
    },
    /// This process has no wgpu software adapter.
    NoSoftwareAdapter {
        /// Adapter name, device type, or the reason the request failed.
        detail: String,
    },
    /// The software adapter was found, but the frame was not drawn.
    Draw {
        /// What device creation or the readback reported.
        detail: String,
    },
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyTarget { width, height } => write!(
                formatter,
                "refusing a {width}×{height} frame before creating a device"
            ),
            Self::NoSoftwareAdapter { detail } => {
                write!(formatter, "no software adapter: {detail}")
            }
            Self::Draw { detail } => write!(formatter, "headless frame: {detail}"),
        }
    }
}

impl std::error::Error for FrameError {}

/// Draw one iced frame on wgpu's software adapter.
///
/// `size` is the physical pixel size. The iced viewport scale is 1, so one
/// logical pixel is one physical pixel. Nothing is opened on screen: there
/// is no surface and no present.
///
/// A [`FrameSize::is_empty`] target returns [`FrameError::EmptyTarget`]
/// before an adapter or a device is requested.
///
/// This allocates GPU resources and waits for the readback. It is not for
/// the audio thread.
///
/// # Examples
///
/// ```
/// use lethalis_widgets::{draw_frame, ClearColour, FrameError, FrameSize};
///
/// let error = draw_frame(
///     FrameSize { width: 0, height: 0 },
///     ClearColour::rgba(0.0, 0.0, 0.0, 1.0),
/// )
/// .unwrap_err();
/// assert!(matches!(
///     error,
///     FrameError::EmptyTarget { width: 0, height: 0 }
/// ));
/// ```
///
/// # Errors
///
/// Returns [`FrameError::EmptyTarget`] when a side is zero,
/// [`FrameError::NoSoftwareAdapter`] when wgpu has no CPU adapter, and
/// [`FrameError::Draw`] when the frame cannot be drawn or read back.
pub fn draw_frame(size: FrameSize, clear: ClearColour) -> Result<Frame, FrameError> {
    draw_frame_with(size, clear, open_software_adapter)
}

/// Draw `paint` into one software-adapter frame, then read it back.
///
/// The size check still happens before `open` creates a device. `paint` runs
/// only after that, on the iced renderer, in logical pixels at scale 1.
pub(crate) fn draw_scene(
    size: FrameSize,
    clear: ClearColour,
    paint: impl FnOnce(&mut iced_wgpu::Renderer),
) -> Result<Frame, FrameError> {
    draw_scene_with(
        size,
        1.0,
        clear,
        |renderer, _| paint(renderer),
        open_software_adapter,
    )
}

/// Draw `paint` into one software-adapter frame at `scale`, then read it back.
///
/// `size` is physical pixels. The size and scale are checked before a device
/// is created. `paint` runs in logical pixels (`physical / scale`).
pub(crate) fn draw_scaled(
    size: FrameSize,
    scale: f32,
    clear: ClearColour,
    paint: impl FnOnce(&mut iced_wgpu::Renderer, &iced_wgpu::graphics::Viewport),
) -> Result<Frame, FrameError> {
    draw_scene_with(size, scale, clear, paint, open_software_adapter)
}

/// Draw into one frame on the software adapter, then read the pixels back.
///
/// `scale` is the iced viewport scale. `size` is physical pixels. `prepare`
/// runs after the device exists and before the screenshot, so a widget can
/// record its primitives on `renderer`.
#[cfg(test)]
pub(crate) fn draw_prepared_frame(
    size: FrameSize,
    scale: f32,
    clear: ClearColour,
    prepare: impl FnOnce(&mut iced_wgpu::Renderer, &iced_wgpu::graphics::Viewport),
) -> Result<Frame, FrameError> {
    draw_scaled(size, scale, clear, prepare)
}

/// Open the software adapter and hand the renderer to `body`.
///
/// No frame is read back. The device is created because `body` needs it.
#[cfg(test)]
pub(crate) fn with_software_renderer<T>(
    body: impl FnOnce(&mut iced_wgpu::Renderer) -> T,
) -> Result<T, FrameError> {
    let mut gpu = open_software_adapter()?;
    Ok(body(&mut gpu.renderer))
}

struct SoftwareGpu {
    renderer: iced_wgpu::Renderer,
    adapter: Adapter,
}

fn open_software_adapter() -> Result<SoftwareGpu, FrameError> {
    let instance = iced_wgpu::wgpu::Instance::new(&iced_wgpu::wgpu::InstanceDescriptor {
        backends: software_backends(),
        ..iced_wgpu::wgpu::InstanceDescriptor::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(
        &iced_wgpu::wgpu::RequestAdapterOptions {
            power_preference: iced_wgpu::wgpu::PowerPreference::LowPower,
            force_fallback_adapter: true,
            compatible_surface: None,
        },
    ))
    .map_err(|error| FrameError::NoSoftwareAdapter {
        detail: format!("{error}. {SOFTWARE_ADAPTER_HINT}"),
    })?;
    let info = adapter.get_info();
    if info.device_type != iced_wgpu::wgpu::DeviceType::Cpu {
        return Err(FrameError::NoSoftwareAdapter {
            detail: format!(
                "fallback adapter {} ({:?}) is not a CPU software adapter",
                info.name, info.device_type
            ),
        });
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&device_descriptor()))
        .map_err(|error| FrameError::Draw {
            detail: format!("software device {}: {error}", info.name),
        })?;
    let engine = iced_wgpu::Engine::new(
        &adapter,
        device,
        queue,
        frame_format(),
        Some(iced_wgpu::graphics::Antialiasing::MSAAx4),
        iced_wgpu::graphics::Shell::headless(),
    );
    let renderer = iced_wgpu::Renderer::new(
        engine,
        iced_wgpu::core::Font::DEFAULT,
        iced_wgpu::core::Pixels(16.0),
    );
    Ok(SoftwareGpu {
        renderer,
        adapter: Adapter {
            name: info.name,
            software: true,
        },
    })
}

fn software_backends() -> iced_wgpu::wgpu::Backends {
    if cfg!(target_os = "windows") {
        iced_wgpu::wgpu::Backends::DX12
    } else {
        iced_wgpu::wgpu::Backends::VULKAN
    }
}

fn device_descriptor() -> iced_wgpu::wgpu::DeviceDescriptor<'static> {
    // Same limits iced's own headless constructor requests.
    iced_wgpu::wgpu::DeviceDescriptor {
        label: Some("lethalis-widgets headless"),
        required_features: iced_wgpu::wgpu::Features::empty(),
        required_limits: iced_wgpu::wgpu::Limits {
            max_bind_groups: 2,
            ..iced_wgpu::wgpu::Limits::default()
        },
        memory_hints: iced_wgpu::wgpu::MemoryHints::MemoryUsage,
        trace: iced_wgpu::wgpu::Trace::Off,
        experimental_features: iced_wgpu::wgpu::ExperimentalFeatures::disabled(),
    }
}

fn frame_format() -> iced_wgpu::wgpu::TextureFormat {
    if iced_wgpu::graphics::color::GAMMA_CORRECTION {
        iced_wgpu::wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        iced_wgpu::wgpu::TextureFormat::Rgba8Unorm
    }
}

const SOFTWARE_ADAPTER_HINT: &str = "On Linux the software adapter is lavapipe \
     (mesa-vulkan-drivers). Windows uses WARP. macOS has no wgpu software adapter.";

/// `open` is the only path that creates a device. [`draw_scene_with`] checks
/// the size before it is called.
fn draw_frame_with(
    size: FrameSize,
    clear: ClearColour,
    open: impl FnOnce() -> Result<SoftwareGpu, FrameError>,
) -> Result<Frame, FrameError> {
    draw_scene_with(size, 1.0, clear, |_, _| {}, open)
}

fn draw_scene_with(
    size: FrameSize,
    scale: f32,
    clear: ClearColour,
    paint: impl FnOnce(&mut iced_wgpu::Renderer, &iced_wgpu::graphics::Viewport),
    open: impl FnOnce() -> Result<SoftwareGpu, FrameError>,
) -> Result<Frame, FrameError> {
    if size.is_empty() {
        return Err(FrameError::EmptyTarget {
            width: size.width,
            height: size.height,
        });
    }
    if !scale.is_finite() || scale <= 0.0 {
        return Err(FrameError::Draw {
            detail: format!("viewport scale {scale} is not positive"),
        });
    }
    let mut gpu = open()?;
    let expected = rgba_len(size)?;
    let viewport = iced_wgpu::graphics::Viewport::with_physical_size(
        iced_wgpu::core::Size::new(size.width, size.height),
        scale,
    );
    gpu.renderer.reset(iced_wgpu::core::Rectangle::with_size(
        viewport.logical_size(),
    ));
    paint(&mut gpu.renderer, &viewport);
    let pixels = gpu.renderer.screenshot(&viewport, clear.iced());
    if pixels.len() != expected {
        return Err(FrameError::Draw {
            detail: format!(
                "screenshot returned {} bytes, expected {expected}",
                pixels.len()
            ),
        });
    }
    Ok(Frame {
        width: size.width,
        height: size.height,
        pixels,
        adapter: gpu.adapter,
    })
}

fn rgba_len(size: FrameSize) -> Result<usize, FrameError> {
    u32_len(size.width)
        .checked_mul(u32_len(size.height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| FrameError::Draw {
            detail: format!(
                "a {}×{} frame does not fit in one buffer",
                size.width, size.height
            ),
        })
}

#[cfg(test)]
mod tests {
    use super::{ClearColour, FrameError, FrameSize, draw_frame, draw_frame_with};

    const CLEAR: ClearColour = ClearColour::rgba(32.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0, 1.0);

    #[test]
    fn a_zero_target_is_refused_before_a_device_is_created() {
        for (width, height) in [(0, 0), (0, 30), (50, 0)] {
            let size = FrameSize { width, height };
            let via_public = draw_frame(size, CLEAR);
            assert_eq!(
                via_public,
                Err(FrameError::EmptyTarget { width, height }),
                "public draw"
            );
            let via_seam = draw_frame_with(size, CLEAR, || panic!("device opened"));
            assert_eq!(
                via_seam,
                Err(FrameError::EmptyTarget { width, height }),
                "device opener"
            );
        }
    }

    #[test]
    fn software_adapter_frame_matches_size_and_clear_colour() {
        let size = FrameSize {
            width: 50,
            height: 30,
        };
        let frame = match draw_frame(size, CLEAR) {
            Ok(frame) => frame,
            Err(FrameError::NoSoftwareAdapter { .. }) if cfg!(target_os = "macos") => return,
            Err(error) => panic!("software frame: {error}"),
        };
        assert_eq!(frame.width, size.width);
        assert_eq!(frame.height, size.height);
        assert_eq!(frame.pixels.len(), 50 * 30 * 4);
        assert!(frame.adapter.software, "{}", frame.adapter.name);
        assert_ne!(frame.adapter.name, "");
        if cfg!(target_os = "linux") {
            assert!(
                frame.adapter.name.to_lowercase().contains("llvmpipe"),
                "{}",
                frame.adapter.name
            );
        }
        let expected = CLEAR.to_rgba8();
        for y in 0..frame.height {
            for x in 0..frame.width {
                let pixel = frame.pixel(x, y).expect("in range");
                assert_eq!(pixel, expected, "pixel {x},{y}");
            }
        }
    }
}
