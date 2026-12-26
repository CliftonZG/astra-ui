//! Retained multi-layer native Metal backend (`MetalRetainedBackend`) and non-blocking
//! background present thread (`ThreadedMetalRenderer`) bypassing `wgpu` + `naga` completely.

pub mod gpu_scene;
pub mod layers;
pub mod mailbox;
pub mod node_cache;
pub mod threaded;

/// Real-time GPU compositing telemetry matching `astra-render-wgpu`'s `GpuFrameStats`.
pub use astra_render::FrameStats as MetalFrameStats;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use self::native::MetalRetainedBackend;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use self::threaded::native::ThreadedMetalRenderer;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use super::gpu_scene::native::GpuBackdropScene;
    use super::layers::native::MetalLayerCache;
    use super::node_cache::{MetalNodeCache, MetalNodeCtx};
    use super::MetalFrameStats;
    use crate::encoders::draw::native::{encode_quad_draw_ring, MetalBufferRing};
    use crate::encoders::frame::{
        build_unified_frame_plan, OrderedDrawBatch, UnifiedFrameConfig,
        UnifiedFramePlan,
    };
    use crate::encoders::text::native::{encode_text_draw_ring, upload_atlas_r8_dirty};
    use crate::pipelines::glass::native::GlassPipeline;
    use crate::pipelines::gradient::native::GradientPipeline;
    use crate::pipelines::image::native::ImagePipeline;
    use crate::pipelines::quad::native::QuadPipeline;
    use crate::pipelines::ripple::native::RipplePipeline;
    use crate::pipelines::text::native::TextPipeline;
    use crate::scissor::{apply_scissor, ScissorBounds};
    use crate::surface::native::MetalSurface;
    use crate::MetalBackend;
    use astra_render::{DisplayList, EffectQuality, Rect};
    use astra_text::{FontStyle, TextEngine};
    use metal::{
        MTLClearColor, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLStoreAction,
        MTLViewport, RenderCommandEncoderRef, RenderPassDescriptor, Texture,
    };
    use std::collections::HashMap;
    use std::time::Instant;

    /// Native Metal retained renderer with per-node `UnifiedFramePlan` caching, zero-copy
    /// direct-to-swapchain fast path, and lazy Dual Kawase Liquid Glass offscreen layers.
    pub struct MetalRetainedBackend {
        pub(crate) backend: MetalBackend,
        pub(crate) surface: MetalSurface,
        pub(crate) quads: QuadPipeline,
        pub(crate) gradients: GradientPipeline,
        pub(crate) images: Option<ImagePipeline>,
        pub(crate) text_pipe: TextPipeline,
        pub(crate) ripples: RipplePipeline,
        pub(crate) glass: Option<GlassPipeline>,
        pub(crate) layers: Option<MetalLayerCache>,
        pub(crate) layers_backdrop_valid: bool,
        pub(crate) last_glass_used_at: Option<Instant>,
        pub(crate) vertex_ring: MetalBufferRing,
        pub(crate) atlas_tex: Texture,
        pub(crate) textures: HashMap<u64, Texture>,
        pub(crate) text_engine: TextEngine,
        pub(crate) backdrop_cache: MetalNodeCache,
        pub(crate) backdrop_scene: GpuBackdropScene,
        pub(crate) overlay_plan: UnifiedFramePlan,
        pub(crate) drawable_size: (u32, u32),
        pub(crate) scale_factor: f32,
        pub(crate) surface_dirty: bool,
        pub(crate) last_resize_at: Instant,
        pub(crate) clear_srgb: (f64, f64, f64, f64),
        pub(crate) effect_quality: EffectQuality,
        pub(crate) fullscreen_check: Option<fn() -> bool>,
        pub stats: MetalFrameStats,
        pub frames_presented: u64,
    }

    impl MetalRetainedBackend {
        /// Initializes native Metal core pipelines (quad, gradient, text, ripple) and a
        /// `CAMetalLayer`; glass and image pipelines + offscreen layers allocate lazily on use.
        pub fn new_with_text_engine(
            width: u32,
            height: u32,
            scale_factor: f64,
            mut text_engine: TextEngine,
        ) -> Result<Self, String> {
            #[cfg(target_os = "macos")]
            if !text_engine.has_glyph_rasterizer() {
                text_engine.set_glyph_rasterizer(Some(std::sync::Arc::new(
                    crate::coretext::native::CoreTextRasterizer::new(),
                )));
            }
            let backend = MetalBackend::new_headless().map_err(|e| e.to_string())?;
            let fmt = MTLPixelFormat::BGRA8Unorm;
            let w = width.max(1);
            let h = height.max(1);
            let surface = MetalSurface::new(backend.device(), w, h, fmt);
            surface.set_contents_scale(scale_factor);
            let quads = QuadPipeline::new(backend.device(), fmt)?;
            let gradients = GradientPipeline::new(backend.device(), fmt)?;
            let text_pipe = TextPipeline::new(backend.device(), fmt)?;
            let ripples = RipplePipeline::new(backend.device(), fmt)?;
            let aw = u64::from(text_engine.atlas().width());
            let ah = u64::from(text_engine.atlas().height());
            let atlas_tex = TextPipeline::create_atlas_texture(backend.device(), aw, ah);

            Ok(Self {
                backend,
                surface,
                quads,
                gradients,
                images: None,
                text_pipe,
                ripples,
                glass: None,
                layers: None,
                layers_backdrop_valid: false,
                last_glass_used_at: None,
                vertex_ring: MetalBufferRing::new(),
                atlas_tex,
                textures: HashMap::new(),
                text_engine,
                backdrop_cache: MetalNodeCache::new(),
                backdrop_scene: GpuBackdropScene::new(),
                overlay_plan: UnifiedFramePlan::default(),
                drawable_size: (w, h),
                scale_factor: astra_render::PixelScale::new(scale_factor as f32, 1.0).factor(),
                surface_dirty: false,
                last_resize_at: Instant::now(),
                clear_srgb: (0.067, 0.075, 0.094, 1.0),
                effect_quality: EffectQuality::Ultra,
                fullscreen_check: None,
                stats: MetalFrameStats {
                    last_path: "init",
                    ..MetalFrameStats::default()
                },
                frames_presented: 0,
            })
        }

        /// Attaches the underlying `CAMetalLayer` to an AppKit `NSView` pointer.
        ///
        /// # Safety
        /// `ns_view` must be a valid non-null `NSView` pointer on the main thread.
        #[cfg(target_os = "macos")]
        pub unsafe fn attach_to_ns_view(&self, ns_view: *mut std::ffi::c_void) {
            self.surface.attach_to_ns_view(ns_view);
        }

        /// Registers an optional fullscreen-transition predicate so macOS live fullscreen
        /// animations skip swapchain contention cleanly.
        pub fn set_fullscreen_check(&mut self, f: fn() -> bool) {
            self.fullscreen_check = Some(f);
        }

        pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
            self.clear_srgb = (r, g, b, a);
        }

        pub fn set_effect_quality(&mut self, quality: EffectQuality) {
            self.effect_quality = quality;
        }

        pub fn set_scale_factor(&mut self, factor: f64) {
            self.scale_factor = astra_render::PixelScale::new(factor as f32, 1.0).factor();
            self.surface.set_contents_scale(factor);
        }

        pub fn on_resize(&mut self, width: u32, height: u32) {
            if (width, height) == self.drawable_size || width == 0 || height == 0 {
                return;
            }
            self.drawable_size = (width, height);
            self.last_resize_at = Instant::now();
            self.surface_dirty = true;
        }

        #[must_use]
        pub fn atlas_glyph_count(&self) -> usize {
            self.text_engine.atlas().glyph_count()
        }

        pub fn update_backdrop_node(
            &mut self,
            node_id: u64,
            list: &DisplayList,
            logical_w: f32,
            logical_h: f32,
            style: FontStyle,
        ) {
            let ctx = MetalNodeCtx {
                logical_w,
                logical_h,
                scale_factor: self.scale_factor,
                drawable_size: (u64::from(self.drawable_size.0), u64::from(self.drawable_size.1)),
                style,
                effect_quality: self.effect_quality,
            };
            self.backdrop_cache
                .update_node(node_id, list, ctx, &mut self.text_engine);
        }

        pub fn remove_backdrop_node(&mut self, node_id: u64) -> bool {
            self.backdrop_cache.remove_node(node_id)
        }

        pub fn begin_overlay(&mut self) {
            self.overlay_plan.batches.clear();
        }

        pub fn submit_overlay_styled(
            &mut self,
            list: &DisplayList,
            logical_w: f32,
            logical_h: f32,
            style: FontStyle,
        ) {
            let cfg = UnifiedFrameConfig {
                viewport: (logical_w, logical_h),
                scale_factor: self.scale_factor,
                drawable_size: (u64::from(self.drawable_size.0), u64::from(self.drawable_size.1)),
                default_style: style,
                effect_quality: self.effect_quality,
            };
            let plan = build_unified_frame_plan(list, &mut self.text_engine, &cfg);
            self.overlay_plan.batches.extend(plan.batches);
        }

        pub fn present_full_backdrop(&mut self) {
            if self.is_in_fullscreen_transition() {
                return;
            }
            self.sync_surface_if_dirty();
            self.backdrop_cache.refresh_stale(
                self.scale_factor,
                (u64::from(self.drawable_size.0), u64::from(self.drawable_size.1)),
                self.effect_quality,
                &mut self.text_engine,
            );
            upload_atlas_r8_dirty(&self.atlas_tex, &mut self.text_engine);

            if self.overlay_has_glass() {
                self.present_layers_full();
            } else {
                self.layers_backdrop_valid = false;
                self.present_direct_to_swapchain(true, &[]);
            }
        }

        pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
            if self.is_in_fullscreen_transition() {
                return;
            }
            let physical_rects: Vec<(u32, u32, u32, u32)> = damage_rects
                .iter()
                .filter_map(|r| self.clamp_rect(*r, self.drawable_size))
                .collect();
            if physical_rects.is_empty() {
                return;
            }
            self.sync_surface_if_dirty();
            self.backdrop_cache.refresh_stale(
                self.scale_factor,
                (u64::from(self.drawable_size.0), u64::from(self.drawable_size.1)),
                self.effect_quality,
                &mut self.text_engine,
            );
            upload_atlas_r8_dirty(&self.atlas_tex, &mut self.text_engine);

            if self.overlay_has_glass() {
                self.present_layers_partial(damage_rects);
            } else {
                self.present_direct_to_swapchain(false, &physical_rects);
            }
        }

        pub(crate) fn present_direct_to_swapchain(
            &mut self,
            is_full_backdrop: bool,
            physical_damage: &[(u32, u32, u32, u32)],
        ) {
            let clear = self.clear_mtl_color();
            self.vertex_ring.begin_frame();
            let device = self.backend.device();
            self.backdrop_scene.sync_if_dirty(device, &self.backdrop_cache);
            let cfg_size = self.drawable_size;

            let committed = objc::rc::autoreleasepool(|| {
                let drawable = self.surface.layer().next_drawable()?;
                let tex = drawable.texture();
                let draw_w = cfg_size.0.min(tex.width() as u32);
                let draw_h = cfg_size.1.min(tex.height() as u32);
                if draw_w == 0 || draw_h == 0 {
                    return None;
                }
                let pass = RenderPassDescriptor::new();
                let att = pass.color_attachments().object_at(0).expect("att 0");
                att.set_texture(Some(tex));
                att.set_load_action(MTLLoadAction::Clear);
                att.set_store_action(MTLStoreAction::Store);
                att.set_clear_color(clear);

                let cmd = self.backend.command_queue().new_command_buffer();
                let enc = cmd.new_render_command_encoder(pass);
                Self::set_viewport(enc, draw_w, draw_h);
                self.backdrop_scene.encode_all(
                    enc,
                    &self.quads,
                    &self.gradients,
                    self.images.as_ref(),
                    &self.text_pipe,
                    &self.ripples,
                    &self.atlas_tex,
                    &self.textures,
                    (draw_w, draw_h),
                    1,
                );
                for batch in &self.overlay_plan.batches {
                    Self::encode_single_batch(
                        device,
                        enc,
                        &self.quads,
                        &self.gradients,
                        self.images.as_ref(),
                        &self.text_pipe,
                        &self.ripples,
                        &self.atlas_tex,
                        &self.textures,
                        &mut self.vertex_ring,
                        batch,
                        (draw_w, draw_h),
                        None,
                        1,
                    );
                }
                enc.end_encoding();
                cmd.present_drawable(drawable);
                cmd.commit();
                Some((cmd.to_owned(), draw_w, draw_h))
            });

            if let Some((cmd, draw_w, draw_h)) = committed {
                self.vertex_ring.track_command_buffer(&cmd);
                self.backdrop_scene.track_command_buffer(&cmd);
                let total_px = u64::from(draw_w) * u64::from(draw_h);
                self.frames_presented += 1;
                self.stats.total_pixels = total_px;
                if is_full_backdrop {
                    self.stats.last_path = "metal_direct";
                    self.stats.full_backdrop_renders += 1;
                    self.stats.damage_pixels = total_px;
                } else {
                    self.stats.last_path = "metal_direct_overlay";
                    self.stats.backdrop_cache_hits += 1;
                    self.stats.damage_pixels = physical_damage
                        .iter()
                        .map(|&(_, _, w, h)| u64::from(w) * u64::from(h))
                        .sum();
                }
            }
        }

        pub(crate) fn overlay_has_glass(&self) -> bool {
            self.overlay_plan.has_glass()
        }

        fn is_in_fullscreen_transition(&self) -> bool {
            self.fullscreen_check.is_some_and(|f| f())
        }

        fn sync_surface_if_dirty(&mut self) {
            if self.surface_dirty && self.drawable_size.0 > 0 && self.drawable_size.1 > 0 {
                self.surface_dirty = false;
                self.surface.resize(self.drawable_size.0, self.drawable_size.1);
            }
        }

        pub(crate) fn clear_mtl_color(&self) -> MTLClearColor {
            // `BGRA8Unorm` blends in perceptual sRGB space; premultiply straight RGB by alpha.
            let a = self.clear_srgb.3.clamp(0.0, 1.0);
            MTLClearColor::new(
                self.clear_srgb.0.clamp(0.0, 1.0) * a,
                self.clear_srgb.1.clamp(0.0, 1.0) * a,
                self.clear_srgb.2.clamp(0.0, 1.0) * a,
                a,
            )
        }

        pub(crate) fn set_viewport(enc: &RenderCommandEncoderRef, w: u32, h: u32) {
            enc.set_viewport(MTLViewport {
                originX: 0.0,
                originY: 0.0,
                width: f64::from(w),
                height: f64::from(h),
                znear: 0.0,
                zfar: 1.0,
            });
        }

        pub(crate) fn clamp_rect(
            &self,
            clip: Rect,
            target_size: (u32, u32),
        ) -> Option<(u32, u32, u32, u32)> {
            let (max_w, max_h) = target_size;
            let x0 = (clip.x * self.scale_factor).floor().max(0.0) as u32;
            let y0 = (clip.y * self.scale_factor).floor().max(0.0) as u32;
            let x1 = ((clip.x + clip.width) * self.scale_factor).ceil().max(0.0) as u32;
            let y1 = ((clip.y + clip.height) * self.scale_factor).ceil().max(0.0) as u32;
            let x0 = x0.min(max_w);
            let y0 = y0.min(max_h);
            let w = x1.min(max_w).saturating_sub(x0);
            let h = y1.min(max_h).saturating_sub(y0);
            (w > 0 && h > 0).then_some((x0, y0, w, h))
        }

        #[allow(clippy::too_many_arguments)]
        pub(crate) fn encode_single_batch(
            device: &metal::Device,
            encoder: &RenderCommandEncoderRef,
            quads: &QuadPipeline,
            gradients: &GradientPipeline,
            images: Option<&ImagePipeline>,
            text_pipe: &TextPipeline,
            ripples: &RipplePipeline,
            atlas_tex: &Texture,
            textures: &HashMap<u64, Texture>,
            ring: &mut MetalBufferRing,
            batch: &OrderedDrawBatch,
            target_size: (u32, u32),
            glass_ctx: Option<(&GlassPipeline, &Texture, [f32; 2])>,
            scissor_div: u64,
        ) {
            let div = scissor_div.max(1);
            let clamp_scissor = |s: ScissorBounds| -> Option<ScissorBounds> {
                let x0 = (s.x / div).min(u64::from(target_size.0));
                let y0 = (s.y / div).min(u64::from(target_size.1));
                let x1 = s
                    .x
                    .saturating_add(s.width)
                    .div_ceil(div)
                    .min(u64::from(target_size.0));
                let y1 = s
                    .y
                    .saturating_add(s.height)
                    .div_ceil(div)
                    .min(u64::from(target_size.1));
                let w = x1.saturating_sub(x0);
                let h = y1.saturating_sub(y0);
                (w > 0 && h > 0).then_some(ScissorBounds {
                    x: x0,
                    y: y0,
                    width: w,
                    height: h,
                })
            };

            match batch {
                OrderedDrawBatch::Quads { scissor, vertices } if !vertices.is_empty() => {
                    if let Some(sc) = clamp_scissor(*scissor) {
                        apply_scissor(encoder, sc);
                        encode_quad_draw_ring(device, encoder, quads, ring, vertices);
                    }
                }
                OrderedDrawBatch::Gradients { scissor, vertices } if !vertices.is_empty() => {
                    if let Some(sc) = clamp_scissor(*scissor) {
                        apply_scissor(encoder, sc);
                        let (buffer, offset) = ring.upload(device, vertices);
                        encoder.set_render_pipeline_state(&gradients.state);
                        encoder.set_vertex_buffer(0, Some(buffer), offset);
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            vertices.len() as u64,
                        );
                    }
                }
                OrderedDrawBatch::Image { scissor, texture_id, vertices }
                    if !vertices.is_empty() =>
                {
                    if let (Some(img_pipe), Some(tex), Some(sc)) =
                        (images, textures.get(texture_id), clamp_scissor(*scissor))
                    {
                        apply_scissor(encoder, sc);
                        let (buffer, offset) = ring.upload(device, vertices);
                        encoder.set_render_pipeline_state(&img_pipe.state);
                        encoder.set_vertex_buffer(0, Some(buffer), offset);
                        encoder.set_fragment_texture(0, Some(tex));
                        encoder.set_fragment_sampler_state(0, Some(&img_pipe.sampler));
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            vertices.len() as u64,
                        );
                    }
                }
                OrderedDrawBatch::Text { scissor, vertices } if !vertices.is_empty() => {
                    if let Some(sc) = clamp_scissor(*scissor) {
                        apply_scissor(encoder, sc);
                        encode_text_draw_ring(device, encoder, text_pipe, atlas_tex, ring, vertices);
                    }
                }
                OrderedDrawBatch::Ripples { scissor, vertices } if !vertices.is_empty() => {
                    if let Some(sc) = clamp_scissor(*scissor) {
                        apply_scissor(encoder, sc);
                        let (buffer, offset) = ring.upload(device, vertices);
                        encoder.set_render_pipeline_state(&ripples.state);
                        encoder.set_vertex_buffer(0, Some(buffer), offset);
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            vertices.len() as u64,
                        );
                    }
                }
                OrderedDrawBatch::Glass { scissor, vertices } if !vertices.is_empty() => {
                    if let (Some((glass, backdrop, uv_scale)), Some(sc)) =
                        (glass_ctx, clamp_scissor(*scissor))
                    {
                        apply_scissor(encoder, sc);
                        glass.encode_glass_draw(device, encoder, backdrop, ring, vertices, uv_scale);
                    }
                }
                _ => {}
            }
        }
    }
}
