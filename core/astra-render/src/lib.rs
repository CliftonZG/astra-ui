//! Retained-mode render tree, display lists, incremental paint invalidation, and GPU resource pool.
//!
//! # Example
//!
//! ```rust
//! use astra_render::{
//!     ColorRgba, DisplayList, DrawCommand, HeadlessBackend, Rect, RenderBackend, RenderTree,
//! };
//!
//! let mut tree = RenderTree::new();
//! tree.insert(1, Rect::new(0.0, 0.0, 100.0, 40.0), None);
//! let stats = tree.rebuild_dirty_only(|_, rect| {
//!     let mut dl = DisplayList::new();
//!     dl.push(DrawCommand::FillRect {
//!         rect,
//!         color: ColorRgba { r: 0.2, g: 0.5, b: 0.9, a: 1.0 },
//!     });
//!     dl
//! });
//! assert_eq!(stats.repainted, 1);
//!
//! let mut backend = HeadlessBackend::default();
//! backend.begin_frame();
//! backend.submit_display_list(&tree.compose(Rect::new(0.0, 0.0, 800.0, 600.0)));
//! backend.present();
//! assert_eq!(backend.frames_presented, 1);
//! ```

pub mod core;
pub mod fx;
pub mod retained;
pub mod tree_sys;

pub use core::glyph_run::{Glyph, GlyphRun};
pub use core::scale::PixelScale;
pub use core::{backend, display_list, geometry, image_source, rich_text, transform, video_source};
pub use image_source::{allocate_image_id, submit_rgba_image, take_pending_rgba_images, PendingRgbaImage};

/// Texture contents may change even if the retained display list is identical.
#[must_use]
pub fn has_pending_uploads() -> bool {
    image_source::has_pending() || video_source::has_pending()
}

pub use video_source::{allocate_video_surface_id, submit_video_frame, take_pending_video_frames, PendingVideoFrame, VideoPixelFormat, VideoPlanes};
pub use fx::{effects, flash_hit_scale9, flash_motion, interaction, oklab, surface_fx};
pub use flash_hit_scale9::{hit_test_path, hit_test_stroke, path_bounds, Scale9Grid, Scale9Patch}; pub use flash_motion::{MotionGuide, MotionPose, ShapeTween}; pub use oklab::{lerp_oklab, Oklab};
pub use surface_fx::{sample_gradient_stops, translate_path, BlendMode, BorderEdges, FillRule, GradientStop, PathCmd, StrokeCap, StrokeJoin, VectorPath};
#[allow(unused_imports)]
pub(crate) use tree_sys::tree_lifecycle;
pub use tree_sys::{damage, resources, tree};

pub use backend::{HeadlessBackend, RenderBackend};
pub use damage::{DamageRegion, FramePlan, LayerId};
pub use display_list::{
    hairline_width, ColorRgba, DisplayList, DrawCommand, GradientDirection, PaintNode, Rect,
    TextAlign, TextWeightStyle, VideoFit,
};
pub use rich_text::{
    resolve_rich_segments, ResolvedRichSegment, RichSpan, SharedText, TextDecoration,
};
pub use effects::{BackdropMaterial, EffectPolicy, EffectQuality};
pub use interaction::{CursorStyle, InteractionState};
pub use resources::{RenderTargetHandle, ResourcePool, TextureHandle, UploadOp};
pub use retained::{
    merge_damage_rect, FrameStats, LayerLifecycle, Mailbox, NodeUpdate, OverlayFrame,
    PendingFrame, PresentKind, StagedFrame, WorkBatch,
};
pub use transform::Transform2D;
pub use tree::{PaintStats, RenderTree};

#[cfg(test)]
mod tests;
