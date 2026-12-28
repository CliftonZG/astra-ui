//! GPU video presentation pipeline and texture pool for `astra-render-wgpu`.
//!
//! Supports two presentation tiers without blocking the UI thread:
//! - **Tier 1 (Zero-Copy External GPU Textures)**: [`ExternalVideoTexture`] registration
//!   binds native `wgpu::Texture` / `wgpu::TextureView` frames (`IOSurface`, `ID3D11Texture2D`,
//!   `DMA-BUF`, `AHardwareBuffer`, WebGPU `copy_external_image_to_texture`) directly by
//!   `surface_id`.
//! - **Tier 2 (Planar YUV Upload & Reuse)**: [`VideoTexturePool`] uploads `NV12` (`R8` + `RG8`)
//!   and `I420` (`R8` + `R8` + `R8`) planes while recycling GPU textures when dimensions match
//!   for zero steady-state allocations.

mod drain;
pub mod external;
pub mod pipeline;
pub mod pool;
pub mod tracker;
pub mod types;

pub use external::{ExternalTextureSource, ExternalVideoTexture};
pub use pipeline::{push_video_quad, VideoDrawBatch, VideoPipeline};
pub use pool::{VideoBindGroupLayouts, VideoTexturePool};
pub use tracker::{PoolAction, VideoPoolConfig, VideoPoolStats, VideoPoolTracker};
pub use types::{
    compute_video_uv_fit, VideoColorRange, VideoColorSpace, VideoFit, VideoPlaneFormat,
    VideoQuadParams, VideoUvRect, VideoVertex, VIDEO_YUV_WGSL,
};
