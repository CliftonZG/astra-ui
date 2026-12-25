//! DisplayList tessellators, scissor-grouped frame encoders, and triple-buffered vertex rings.

pub mod draw;
pub mod frame;
pub mod text;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use draw::native::{encode_quad_draw, encode_quad_draw_ring, MetalBufferRing};
pub use draw::{push_metal_quad, push_metal_quad_styled, tessellate_quads};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use frame::native::{
    encode_display_list_gradients_ring, encode_display_list_images_ring,
    encode_display_list_quads, encode_display_list_quads_ring, encode_display_list_unified_ring,
    QuadFrameParams, UnifiedFrameParams, UnifiedPipelines,
};
pub use frame::{
    build_scissored_gradient_batches, build_scissored_image_batches, build_scissored_quad_batches,
    build_unified_frame_plan, color_to_linear, push_metal_circle, push_metal_cubic_bezier,
    push_metal_hairline, push_metal_line_segment, srgb_to_linear, OrderedDrawBatch,
    ScissoredGradientBatch, ScissoredImageBatch, ScissoredQuadBatch, UnifiedFrameConfig,
    UnifiedFramePlan,
};
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use text::native::{
    encode_display_list_text, encode_display_list_text_ring, encode_text_draw,
    encode_text_draw_ring, upload_atlas_r8, TextFrameParams,
};
pub use text::{build_scissored_text_batches, push_metal_glyph_quad, ScissoredTextBatch};
