//! Direct native Metal backend for Astra UI on macOS and iOS.
//!
//! Bypasses `wgpu` + `naga` translation and internal residency pools to talk directly to
//! `MTLDevice` and `MTLCommandQueue` using the `metal` crate already in `Cargo.lock`.

pub mod draw;
pub mod frame_encoder;
pub mod gradient_pipeline;
pub mod pipeline;
pub mod scissor;
pub mod surface;
pub mod text_draw;
pub mod text_pipeline;
pub mod vector_path;
pub use draw::{push_metal_quad, tessellate_quads};
pub use frame_encoder::{
    build_scissored_quad_batches, color_to_linear, srgb_to_linear, ScissoredQuadBatch,
};
pub use gradient_pipeline::MetalGradientVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use gradient_pipeline::native::GradientPipeline;
pub use vector_path::{tessellate_path_fill, tessellate_path_stroke, PathCmd};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use frame_encoder::native::{
    encode_display_list_quads, encode_display_list_quads_ring, QuadFrameParams,
};
pub use scissor::{ClipStack, ScissorBounds};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use scissor::apply_scissor;
pub use text_draw::{build_scissored_text_batches, push_metal_glyph_quad, ScissoredTextBatch};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use draw::native::{encode_quad_draw, encode_quad_draw_ring, MetalBufferRing};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use text_draw::native::{
    encode_display_list_text, encode_display_list_text_ring, encode_text_draw,
    encode_text_draw_ring, upload_atlas_r8, TextFrameParams,
};
pub use pipeline::MetalQuadVertex;
pub use text_pipeline::MetalTextVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use pipeline::native::QuadPipeline;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use surface::native::MetalSurface;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use text_pipeline::native::TextPipeline;

use astra_render::{DisplayList, RenderBackend};

/// Clear color in linear RGBA.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClearColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Default for ClearColor {
    fn default() -> Self {
        Self {
            r: 0.067,
            g: 0.075,
            b: 0.094,
            a: 1.0,
        }
    }
}

/// Errors returned while initializing [`MetalBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetalError {
    /// No Metal-capable GPU device is available on this system.
    NoDevice,
    /// Current target OS does not support Metal.
    UnsupportedPlatform,
}

impl std::fmt::Display for MetalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDevice => f.write_str("no Metal GPU device available"),
            Self::UnsupportedPlatform => f.write_str("Metal is only supported on macOS and iOS"),
        }
    }
}

impl std::error::Error for MetalError {}

/// Native Metal backend implementing [`RenderBackend`].
pub struct MetalBackend {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    device: metal::Device,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    command_queue: metal::CommandQueue,
    pub clear_color: ClearColor,
    pub frames_presented: u64,
    pub last_command_count: usize,
    pub viewport_size: (u32, u32),
    pending_commands: Vec<astra_render::DrawCommand>,
}

impl MetalBackend {
    /// Creates a headless Metal backend bound to the system default `MTLDevice`.
    pub fn new_headless() -> Result<Self, MetalError> {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            let device = metal::Device::system_default().ok_or(MetalError::NoDevice)?;
            let command_queue = device.new_command_queue();
            Ok(Self {
                device,
                command_queue,
                clear_color: ClearColor::default(),
                frames_presented: 0,
                last_command_count: 0,
                viewport_size: (0, 0),
                pending_commands: Vec::new(),
            })
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            Err(MetalError::UnsupportedPlatform)
        }
    }

    /// Returns `true` if a Metal device is available on the host.
    #[must_use]
    pub fn is_available() -> bool {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            metal::Device::system_default().is_some()
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            false
        }
    }

    /// Returns the native GPU device name reported by Metal.
    #[must_use]
    pub fn device_name(&self) -> String {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            self.device.name().to_string()
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            String::from("unsupported")
        }
    }

    /// Borrows the underlying `metal::Device` for creating pipelines, buffers, and textures.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[must_use]
    pub fn device(&self) -> &metal::Device {
        &self.device
    }

    /// Borrows the underlying `metal::CommandQueue` for encoding Metal command buffers.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[must_use]
    pub fn command_queue(&self) -> &metal::CommandQueue {
        &self.command_queue
    }

    /// Sets the clear color used for subsequent render passes.
    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.clear_color = ClearColor { r, g, b, a };
    }
}

impl RenderBackend for MetalBackend {
    fn begin_frame(&mut self) {
        self.pending_commands.clear();
    }

    fn submit_display_list(&mut self, list: &DisplayList) {
        self.pending_commands.extend_from_slice(&list.commands);
    }

    fn present(&mut self) {
        self.last_command_count = self.pending_commands.len();
        self.pending_commands.clear();
        self.frames_presented += 1;
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        self.viewport_size = (width, height);
    }

    fn on_device_loss(&mut self) {
        self.pending_commands.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{ColorRgba, DrawCommand, Rect};

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[test]
    fn headless_metal_device_initializes_and_implements_render_backend() {
        assert!(MetalBackend::is_available());
        let mut backend = MetalBackend::new_headless().expect("init Metal device");
        assert!(!backend.device_name().is_empty());

        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 120.0, 40.0),
            color: ColorRgba {
                r: 0.2,
                g: 0.5,
                b: 0.9,
                a: 1.0,
            },
        });
        backend.begin_frame();
        backend.submit_display_list(&dl);
        backend.present();
        assert_eq!(backend.frames_presented, 1);
        assert_eq!(backend.last_command_count, 1);
    }
}
