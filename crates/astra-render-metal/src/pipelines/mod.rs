//! Direct native Metal Shading Language (MSL) render pipeline states.

pub mod gradient;
pub mod image;
pub mod quad;
pub mod text;

pub use gradient::MetalGradientVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use gradient::native::GradientPipeline;
pub use image::MetalImageVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use image::native::ImagePipeline;
pub use quad::MetalQuadVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use quad::native::QuadPipeline;
pub use text::MetalTextVertex;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use text::native::TextPipeline;
