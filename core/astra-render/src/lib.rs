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

pub use core::scale::PixelScale;
pub use core::{backend, display_list, geometry, image_source, rich_text, transform, video_source};
pub use image_source::{allocate_image_id, submit_rgba_image, take_pending_rgba_images, PendingRgbaImage};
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
mod tests {
    use super::*;

    #[test]
    fn clean_nodes_reuse_cached_display_lists() {
        let mut tree = RenderTree::new();
        tree.insert(1, Rect::new(0.0, 0.0, 100.0, 40.0), None);
        tree.insert(2, Rect::new(120.0, 0.0, 100.0, 40.0), Some(9));

        let first = tree.rebuild_dirty_only(|_, rect| {
            let mut dl = DisplayList::new();
            dl.push(DrawCommand::StrokeRect {
                rect,
                width: 1.0,
                color: ColorRgba {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
            });
            dl
        });
        assert_eq!(first.repainted, 2);
        assert_eq!(first.reused, 0);

        tree.mark_paint_dirty(1);
        let second = tree.rebuild_dirty_only(|_, _| DisplayList::new());
        assert_eq!(second.repainted, 1);
        assert_eq!(second.reused, 1);
        assert_eq!(second.damage_rect, Some(Rect::new(0.0, 0.0, 100.0, 40.0)));
    }

    #[test]
    fn resource_pool_requeues_uploads_on_device_loss() {
        let mut pool = ResourcePool::new();
        let tex = pool.allocate_texture(64, 64, 16_384);
        assert_eq!(pool.drain_uploads().len(), 1);
        assert_eq!(pool.estimated_bytes(), 16_384);

        pool.handle_device_loss();
        assert_eq!(pool.generation(), 1);
        assert_eq!(pool.drain_uploads().len(), 1);
        assert!(pool.release(tex));
        assert_eq!(pool.estimated_bytes(), 0);
    }

    #[test]
    fn overlay_caret_blink_produces_partial_frame_plan_and_tracks_old_bounds() {
        let vp = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let mut tree = RenderTree::new();
        tree.insert_on_layer(1, LayerId::BACKDROP, vp, None);
        tree.insert_on_layer(
            100,
            LayerId::OVERLAY,
            Rect::new(100.0, 100.0, 2.0, 18.0),
            None,
        );

        let (p1, s1) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert!(matches!(p1, FramePlan::FullBackdrop { .. }));
        assert_eq!(s1.repainted, 2);

        // Clean frame must be NoOp.
        let (p2, _) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert_eq!(p2, FramePlan::NoOp);

        // Moving caret marks both old and new rects damaged on OVERLAY only.
        tree.update_bounds(100, Rect::new(220.0, 100.0, 2.0, 18.0));
        let (p3, s3) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert_eq!(s3.repainted, 1);
        assert_eq!(s3.reused, 1);
        match p3 {
            FramePlan::OverlayPartial {
                damage_rects,
                damage_ratio,
            } => {
                assert_eq!(damage_rects.len(), 2);
                assert!(damage_ratio < 0.001);
            }
            other => panic!("expected OverlayPartial, got {other:?}"),
        }
    }

    #[test]
    fn clipped_out_node_emits_single_erase_then_noop() {
        let vp = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let editor_clip = Rect::new(200.0, 80.0, 600.0, 400.0);
        let mut tree = RenderTree::new();
        tree.insert_on_layer(1, LayerId::BACKDROP, vp, None);
        tree.insert_on_layer(
            100,
            LayerId::OVERLAY,
            Rect::new(250.0, 120.0, 6.0, 20.0),
            None,
        );
        tree.set_clip_rect(100, Some(editor_clip));
        assert!(tree.is_node_visible(100, vp));

        // 1. Initial frame paints backdrop + visible caret.
        let (p1, s1) = tree.plan_and_rebuild(vp, |id, rect| {
            let mut dl = DisplayList::new();
            if id == 100 {
                dl.push(DrawCommand::FillRect {
                    rect,
                    color: ColorRgba {
                        r: 0.2,
                        g: 0.6,
                        b: 1.0,
                        a: 1.0,
                    },
                });
            }
            dl
        });
        assert!(matches!(p1, FramePlan::FullBackdrop { .. }));
        assert_eq!(s1.repainted, 2);

        // 2. Scroll caret completely outside editor clip: emits ONE erase damage rect for old bounds.
        tree.update_bounds(100, Rect::new(250.0, 40.0, 6.0, 20.0));
        assert!(!tree.is_node_visible(100, vp));
        let mut painter_calls = 0;
        let (p2, s2) = tree.plan_and_rebuild(vp, |_, _| {
            painter_calls += 1;
            DisplayList::new()
        });
        assert_eq!(painter_calls, 0);
        assert_eq!(s2.culled, 1);
        assert_eq!(s2.repainted, 0);
        match p2 {
            FramePlan::OverlayPartial { damage_rects, .. } => {
                assert_eq!(damage_rects, vec![Rect::new(250.0, 120.0, 6.0, 20.0)]);
            }
            other => panic!("expected single erase OverlayPartial, got {other:?}"),
        }
        assert!(tree.compose_layer(LayerId::OVERLAY, vp).is_empty());

        // 3. Dirtying / blinking while still offscreen MUST be a pure NoOp with zero painter calls.
        tree.mark_paint_dirty(100);
        let (p3, s3) = tree.plan_and_rebuild(vp, |_, _| {
            painter_calls += 1;
            DisplayList::new()
        });
        assert_eq!(p3, FramePlan::NoOp);
        assert_eq!(painter_calls, 0);
        assert_eq!(s3.culled, 1);
        assert_eq!(s3.repainted, 0);

        // 4. Partially clipped caret (half above top edge) clamps damage to clip_rect and wraps PushClip/PopClip.
        tree.update_bounds(100, Rect::new(250.0, 70.0, 6.0, 20.0));
        assert!(tree.is_node_visible(100, vp));
        let (p4, s4) = tree.plan_and_rebuild(vp, |_, rect| {
            let mut dl = DisplayList::new();
            dl.push(DrawCommand::FillRect {
                rect,
                color: ColorRgba {
                    r: 0.2,
                    g: 0.6,
                    b: 1.0,
                    a: 1.0,
                },
            });
            dl
        });
        assert_eq!(s4.repainted, 1);
        match p4 {
            FramePlan::OverlayPartial { damage_rects, .. } => {
                assert_eq!(damage_rects, vec![Rect::new(250.0, 80.0, 6.0, 10.0)]);
            }
            other => panic!("expected clamped OverlayPartial, got {other:?}"),
        }
        let ov = tree.compose_layer(LayerId::OVERLAY, vp);
        assert!(
            matches!(ov.commands.first(), Some(DrawCommand::PushClip { rect }) if *rect == editor_clip)
        );
        assert!(matches!(ov.commands.last(), Some(DrawCommand::PopClip)));
    }

    #[test]
    fn effect_policy_allows_per_surface_override_and_graceful_downgrade() {
        let tint = ColorRgba {
            r: 0.1,
            g: 0.12,
            b: 0.16,
            a: 0.55,
        };
        let glass = BackdropMaterial::LiquidGlass {
            tint,
            blur_radius: 18.0,
            refraction: 6.0,
            dispersion: 0.8,
            rim_light: 0.7,
            thickness: 14.0,
            saturation: 1.25,
        };
        assert_eq!(glass.sample_radius(), 24.0);
        assert!(matches!(
            glass.resolve_for(EffectQuality::Ultra, EffectPolicy::FollowGlobal),
            BackdropMaterial::LiquidGlass { .. }
        ));
        assert!(matches!(
            glass.resolve_for(EffectQuality::Balanced, EffectPolicy::FollowGlobal),
            BackdropMaterial::Frosted { .. }
        ));
        assert!(matches!(
            glass.resolve_for(EffectQuality::Lightweight, EffectPolicy::FollowGlobal),
            BackdropMaterial::Tinted { .. }
        ));
        assert!(matches!(
            glass.resolve_for(EffectQuality::Opaque, EffectPolicy::FollowGlobal),
            BackdropMaterial::Solid { .. }
        ));
        assert!(matches!(
            glass.resolve_for(
                EffectQuality::Opaque,
                EffectPolicy::Force(EffectQuality::Ultra)
            ),
            BackdropMaterial::LiquidGlass { .. }
        ));
        assert!(matches!(
            glass.resolve_for(
                EffectQuality::Ultra,
                EffectPolicy::Cap(EffectQuality::Lightweight)
            ),
            BackdropMaterial::Tinted { .. }
        ));
    }

    #[test]
    fn backdrop_damage_invalidates_glass_overlay_within_sample_radius() {
        let vp = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let mut tree = RenderTree::new();
        tree.insert_on_layer(
            1,
            LayerId::BACKDROP,
            Rect::new(100.0, 100.0, 40.0, 40.0),
            None,
        );
        tree.insert_on_layer(
            2,
            LayerId::OVERLAY,
            Rect::new(150.0, 100.0, 120.0, 80.0),
            None,
        );
        tree.set_backdrop_sample_radius(2, 20.0);

        let _ = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        // Damage node 1 (ends at x=140). Node 2 starts at x=150 with 20px sample halo (reaches x=130).
        tree.mark_paint_dirty(1);
        let (plan, _) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        match plan {
            FramePlan::FullBackdrop { damage_rects } => {
                let union = damage_rects.into_iter().reduce(Rect::union).unwrap();
                assert!(
                    union.x + union.width >= 270.0,
                    "expected halo damage to include glass overlay"
                );
            }
            other => panic!("expected FullBackdrop, got {other:?}"),
        }
    }

    #[test]
    fn culled_backdrop_node_is_reported_then_cleared_on_next_plan() {
        let vp = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let mut tree = RenderTree::new();
        tree.insert_on_layer(
            1,
            LayerId::BACKDROP,
            Rect::new(960.0, 40.0, 320.0, 720.0),
            None,
        );

        let (initial, _) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert!(matches!(initial, FramePlan::FullBackdrop { .. }));
        assert!(tree.culled_nodes().is_empty());

        tree.update_bounds(1, Rect::new(1280.0, 40.0, 0.0, 720.0));
        let (collapsed, stats) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert!(matches!(collapsed, FramePlan::FullBackdrop { .. }));
        assert_eq!(stats.culled, 1);
        assert_eq!(tree.culled_nodes(), &[1]);

        let (settled, _) = tree.plan_and_rebuild(vp, |_, _| DisplayList::new());
        assert_eq!(settled, FramePlan::NoOp);
        assert!(tree.culled_nodes().is_empty());
    }

    #[test]
    fn styled_text_icon_and_rounded_image_commands_roundtrip_serde() {
        assert_eq!(TextWeightStyle::default(), TextWeightStyle::Sans);

        let color = ColorRgba {
            r: 0.9,
            g: 0.92,
            b: 0.96,
            a: 1.0,
        };
        let tint = ColorRgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.85,
        };
        let rect = Rect::new(10.0, 20.0, 48.0, 48.0);

        let mut dl = DisplayList::new();
        dl.push(DrawCommand::StyledTextRun {
            origin: (12.0, 34.0),
            text: "hello".to_string(),
            font_size: 14.0,
            style: TextWeightStyle::MonoBold,
            color,
        });
        dl.push(DrawCommand::Icon {
            rect,
            name: "folder".to_string(),
            color,
        });
        dl.push(DrawCommand::RoundedImage {
            rect,
            radius: 8.0,
            texture_id: 42,
            tint,
        });

        let json = serde_json::to_string(&dl).expect("serialize display list");
        let decoded: DisplayList = serde_json::from_str(&json).expect("deserialize display list");
        assert_eq!(decoded, dl);
        assert_eq!(decoded.len(), 3);
    }

    #[test]
    fn interaction_state_and_cursor_style_defaults_and_serde() {
        assert_eq!(CursorStyle::default(), CursorStyle::Default);

        let idle = InteractionState::new();
        assert_eq!(idle, InteractionState::default());
        assert!(!idle.is_active());

        let state = InteractionState {
            hovered: true,
            pressed: false,
            focused: true,
            cursor: CursorStyle::ColResize,
        };
        assert!(state.is_active());

        let all_cursors = [
            CursorStyle::Default,
            CursorStyle::Pointer,
            CursorStyle::Text,
            CursorStyle::ColResize,
            CursorStyle::RowResize,
            CursorStyle::Grab,
            CursorStyle::Grabbing,
        ];
        for cursor in all_cursors {
            let encoded = serde_json::to_string(&InteractionState { cursor, ..state })
                .expect("serialize interaction state");
            let decoded: InteractionState =
                serde_json::from_str(&encoded).expect("deserialize interaction state");
            assert_eq!(decoded.cursor, cursor);
        }
    }

    #[test]
    fn hairline_width_scales_and_clamps_dpi() {
        assert!((hairline_width(1.0) - 1.0).abs() < f32::EPSILON);
        assert!((hairline_width(2.0) - 0.5).abs() < f32::EPSILON);
        assert!((hairline_width(3.0) - (1.0 / 3.0)).abs() < 1e-6);
        assert!((hairline_width(0.5) - 2.0).abs() < f32::EPSILON);
        assert!((hairline_width(0.25) - 2.0).abs() < f32::EPSILON);
        assert!((hairline_width(8.0) - 0.25).abs() < f32::EPSILON);
    }

    #[test]
    fn rect_snap_to_pixel_aligns_to_physical_grid() {
        let r = Rect::new(10.3, 20.6, 100.4, 40.7);
        assert_eq!(r.snap_to_pixel(1.0), Rect::new(10.0, 21.0, 100.0, 41.0));
        assert_eq!(r.snap_to_pixel(2.0), Rect::new(10.5, 20.5, 100.5, 40.5));
        assert_eq!(r.snap_to_pixel(0.5), Rect::new(10.0, 20.0, 100.0, 40.0));
        assert_eq!(
            Rect::new(1.1, 2.2, 3.3, 4.4).snap_to_pixel(8.0),
            Rect::new(1.0, 2.25, 3.25, 4.5)
        );
    }

    #[test]
    fn hairline_command_roundtrips_serde() {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::Hairline {
            x0: 12.0,
            y0: 48.5,
            x1: 320.0,
            y1: 48.5,
            color: ColorRgba {
                r: 0.3,
                g: 0.35,
                b: 0.4,
                a: 1.0,
            },
        });
        let json = serde_json::to_string(&dl).expect("serialize hairline display list");
        let decoded: DisplayList =
            serde_json::from_str(&json).expect("deserialize hairline display list");
        assert_eq!(decoded, dl);
        assert_eq!(decoded.len(), 1);
    }

    #[test]
    fn linear_gradient_command_roundtrips_serde() {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::LinearGradient {
            rect: Rect::new(0.0, 0.0, 200.0, 60.0),
            radius: 10.0,
            angle_deg: 90.0,
            start_color: ColorRgba {
                r: 0.1,
                g: 0.4,
                b: 0.9,
                a: 1.0,
            },
            end_color: ColorRgba {
                r: 0.6,
                g: 0.2,
                b: 0.8,
                a: 1.0,
            },
        });
        let json = serde_json::to_string(&dl).expect("serialize gradient display list");
        let decoded: DisplayList =
            serde_json::from_str(&json).expect("deserialize gradient display list");
        assert_eq!(decoded, dl);
    }
}
