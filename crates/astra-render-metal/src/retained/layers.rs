//! Lazy half-resolution `MetalLayerCache` + split-command-buffer Dual Kawase Liquid Glass
//! passes for [`super::MetalRetainedBackend`].
//!
//! Full-res backdrop UI renders straight into the swapchain drawable at 2x Retina sharpness,
//! while `backdrop_tex` is allocated at half resolution (8 MB fullscreen vs 32 MB) solely for
//! Liquid Glass refraction + Kawase blur. Splitting the Kawase blur into its own command buffer
//! keeps `AGXMetal`'s per-command-buffer tile/parameter heap high-water mark low.

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod native {
    use super::super::MetalRetainedBackend;
    use crate::pipelines::glass::native::GlassPipeline;
    use astra_render::Rect;
    use metal::{
        MTLLoadAction, MTLPixelFormat, MTLStorageMode, MTLStoreAction, MTLTextureUsage,
        RenderPassDescriptor, Texture, TextureDescriptor,
    };
    use std::time::{Duration, Instant};

    /// Cooldown before releasing idle offscreen `backdrop_tex` + Kawase pyramid after glass closes.
    pub(crate) const LAYER_RECLAIM_IDLE: Duration = Duration::from_secs(15);
    /// Cooldown before shrinking oversized `backdrop_tex` while glass remains open.
    pub(crate) const LAYER_SHRINK_IDLE: Duration = Duration::from_secs(60);

    pub(crate) struct MetalLayerCache {
        pub backdrop_tex: Texture,
        pub width: u32,
        pub height: u32,
    }

    impl MetalLayerCache {
        pub(crate) fn new(
            device: &metal::Device,
            width: u32,
            height: u32,
            format: MTLPixelFormat,
        ) -> Self {
            let desc = TextureDescriptor::new();
            desc.set_pixel_format(format);
            desc.set_width(u64::from(width.max(1)));
            desc.set_height(u64::from(height.max(1)));
            desc.set_storage_mode(MTLStorageMode::Private);
            desc.set_usage(MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead);
            Self {
                backdrop_tex: device.new_texture(&desc),
                width: width.max(1),
                height: height.max(1),
            }
        }
    }

    impl MetalRetainedBackend {
        fn half_drawable_size(&self) -> (u32, u32) {
            ((self.drawable_size.0 / 2).max(1), (self.drawable_size.1 / 2).max(1))
        }

        pub(crate) fn time_until_layer_reclaim(&self) -> Option<Duration> {
            if self.layers.is_none() || self.overlay_has_glass() {
                return None;
            }
            let elapsed = self
                .last_glass_used_at
                .map(|t| t.elapsed())
                .unwrap_or(LAYER_RECLAIM_IDLE);
            Some(LAYER_RECLAIM_IDLE.saturating_sub(elapsed))
        }

        pub(crate) fn reclaim_idle_layers(&mut self) {
            if self.time_until_layer_reclaim() == Some(Duration::ZERO) {
                self.vertex_ring.release_completed(true);
                self.layers = None;
                self.layers_backdrop_valid = false;
                self.last_glass_used_at = None;
                if let Some(glass) = self.glass.as_mut() {
                    glass.drop_pyramid();
                }
            }
        }

        pub(crate) fn release_completed_gpu_work(&mut self) {
            self.vertex_ring.release_completed(false);
        }

        pub(crate) fn time_until_layer_shrink(&self) -> Option<Duration> {
            let layers = self.layers.as_ref()?;
            if !self.overlay_has_glass() {
                return None;
            }
            if self.drawable_size.0 == 0 || self.drawable_size.1 == 0 || self.surface_dirty {
                return None;
            }
            let (half_w, half_h) = self.half_drawable_size();
            let target_w = half_w.div_ceil(128) * 128;
            let target_h = half_h.div_ceil(128) * 128;
            let backing_px = u64::from(layers.width) * u64::from(layers.height);
            let active_px = u64::from(half_w) * u64::from(half_h);
            if (target_w < layers.width || target_h < layers.height)
                && active_px * 100 < backing_px * 75
            {
                Some(LAYER_SHRINK_IDLE.saturating_sub(self.last_resize_at.elapsed()))
            } else {
                None
            }
        }

        pub(crate) fn shrink_layers_if_due(&mut self) {
            if self.time_until_layer_shrink() == Some(Duration::ZERO) {
                self.present_full_backdrop();
            }
        }

        pub(crate) fn ensure_layers(&mut self, allow_shrink: bool) -> bool {
            if self.drawable_size.0 == 0 || self.drawable_size.1 == 0 {
                return false;
            }
            if self.glass.is_none() {
                match GlassPipeline::new(self.backend.device(), self.surface.pixel_format()) {
                    Ok(g) => self.glass = Some(g),
                    Err(_) => return false,
                }
            }
            let (half_w, half_h) = self.half_drawable_size();
            let target_w = half_w.div_ceil(128) * 128;
            let target_h = half_h.div_ceil(128) * 128;
            let should_shrink =
                allow_shrink && self.time_until_layer_shrink() == Some(Duration::ZERO);
            let fmt = self.surface.pixel_format();

            match self.layers.as_ref() {
                None => {
                    self.layers = Some(MetalLayerCache::new(
                        self.backend.device(),
                        target_w,
                        target_h,
                        fmt,
                    ));
                    if let Some(g) = self.glass.as_mut() {
                        g.resize(target_w, target_h);
                    }
                    self.layers_backdrop_valid = false;
                    true
                }
                Some(layers) => {
                    let need_grow = half_w > layers.width || half_h > layers.height;
                    if need_grow || should_shrink {
                        let (next_w, next_h) = if need_grow {
                            (
                                half_w.max(layers.width).div_ceil(256) * 256,
                                half_h.max(layers.height).div_ceil(256) * 256,
                            )
                        } else {
                            (target_w, target_h)
                        };
                        self.layers = Some(MetalLayerCache::new(
                            self.backend.device(),
                            next_w,
                            next_h,
                            fmt,
                        ));
                        if let Some(g) = self.glass.as_mut() {
                            g.resize(next_w, next_h);
                        }
                        self.layers_backdrop_valid = false;
                        true
                    } else {
                        false
                    }
                }
            }
        }

        pub(crate) fn present_layers_full(&mut self) {
            self.last_glass_used_at = Some(Instant::now());
            self.ensure_layers(true);
            let clear = self.clear_mtl_color();
            let (half_w, half_h) = self.half_drawable_size();
            let (Some(layers), Some(glass)) = (self.layers.as_ref(), self.glass.as_mut()) else {
                self.present_direct_to_swapchain(true, &[]);
                return;
            };
            let blur_w = half_w.min(layers.width);
            let blur_h = half_h.min(layers.height);
            let layer_w = layers.width;
            let layer_h = layers.height;
            let uv_scale = [
                (blur_w as f32 / layer_w.max(1) as f32).clamp(0.0, 1.0),
                (blur_h as f32 / layer_h.max(1) as f32).clamp(0.0, 1.0),
            ];
            self.vertex_ring.begin_frame();

            let committed = objc::rc::autoreleasepool(|| {
                let drawable = self.surface.layer().next_drawable()?;
                let swap_tex = drawable.texture();
                let swap_w = self.drawable_size.0.min(swap_tex.width() as u32);
                let swap_h = self.drawable_size.1.min(swap_tex.height() as u32);
                if swap_w == 0 || swap_h == 0 {
                    return None;
                }
                let queue = self.backend.command_queue();
                let device = self.backend.device();

                // Command buffer 1: half-res backdrop + Dual Kawase blur pyramid (isolated from
                // the full-res swapchain pass so AGXMetal keeps tile parameter pools small).
                {
                    let blur_cmd = queue.new_command_buffer();
                    let pass = RenderPassDescriptor::new();
                    let att = pass.color_attachments().object_at(0).expect("att 0");
                    att.set_texture(Some(&layers.backdrop_tex));
                    att.set_load_action(MTLLoadAction::Clear);
                    att.set_store_action(MTLStoreAction::Store);
                    att.set_clear_color(clear);
                    let enc = blur_cmd.new_render_command_encoder(pass);
                    Self::set_viewport(enc, blur_w, blur_h);
                    for batch in self.backdrop_cache.iter_batches() {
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
                            (blur_w, blur_h),
                            None,
                            2,
                        );
                    }
                    enc.end_encoding();
                    glass.mark_blur_dirty();
                    glass.rebuild_blur_if_needed(
                        device,
                        blur_cmd,
                        &layers.backdrop_tex,
                        layer_w,
                        layer_h,
                    );
                    blur_cmd.commit();
                }

                // Command buffer 2: single full-res 2x Retina pass onto swapchain (backdrop +
                // overlay + Liquid Glass sampling the half-res backdrop & Kawase pyramid).
                let present_cmd = queue.new_command_buffer();
                {
                    let pass = RenderPassDescriptor::new();
                    let att = pass.color_attachments().object_at(0).expect("att 0");
                    att.set_texture(Some(swap_tex));
                    att.set_load_action(MTLLoadAction::Clear);
                    att.set_store_action(MTLStoreAction::Store);
                    att.set_clear_color(clear);
                    let enc = present_cmd.new_render_command_encoder(pass);
                    Self::set_viewport(enc, swap_w, swap_h);
                    for batch in self.backdrop_cache.iter_batches() {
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
                            (swap_w, swap_h),
                            None,
                            1,
                        );
                    }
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
                            (swap_w, swap_h),
                            Some((glass, &layers.backdrop_tex, uv_scale)),
                            1,
                        );
                    }
                    enc.end_encoding();
                }

                present_cmd.present_drawable(drawable);
                present_cmd.commit();
                Some((present_cmd.to_owned(), swap_w, swap_h))
            });

            if let Some((cmd, swap_w, swap_h)) = committed {
                self.vertex_ring.track_command_buffer(&cmd);
                let total_px = u64::from(swap_w) * u64::from(swap_h);
                self.frames_presented += 1;
                self.layers_backdrop_valid = true;
                self.stats.last_path = "metal_full_glass";
                self.stats.full_backdrop_renders += 1;
                self.stats.damage_pixels = total_px;
                self.stats.total_pixels = total_px;
            }
        }

        pub(crate) fn present_layers_partial(&mut self, damage_rects: &[Rect]) {
            if self.layers.is_none()
                || !self.layers_backdrop_valid
                || self.time_until_layer_shrink() == Some(Duration::ZERO)
            {
                self.present_full_backdrop();
                return;
            }
            self.last_glass_used_at = Some(Instant::now());
            if self.ensure_layers(false) {
                self.present_full_backdrop();
                return;
            }
            let damage_px: u64 = damage_rects
                .iter()
                .filter_map(|r| self.clamp_rect(*r, self.drawable_size))
                .map(|(_, _, sw, sh)| u64::from(sw) * u64::from(sh))
                .sum();
            if damage_px == 0 {
                return;
            }
            let clear = self.clear_mtl_color();
            let (half_w, half_h) = self.half_drawable_size();
            let (Some(layers), Some(glass)) = (self.layers.as_ref(), self.glass.as_mut()) else {
                return;
            };
            let blur_w = half_w.min(layers.width);
            let blur_h = half_h.min(layers.height);
            let layer_w = layers.width;
            let layer_h = layers.height;
            let uv_scale = [
                (blur_w as f32 / layer_w.max(1) as f32).clamp(0.0, 1.0),
                (blur_h as f32 / layer_h.max(1) as f32).clamp(0.0, 1.0),
            ];
            self.vertex_ring.begin_frame();

            let committed = objc::rc::autoreleasepool(|| {
                let drawable = self.surface.layer().next_drawable()?;
                let swap_tex = drawable.texture();
                let swap_w = self.drawable_size.0.min(swap_tex.width() as u32);
                let swap_h = self.drawable_size.1.min(swap_tex.height() as u32);
                if swap_w == 0 || swap_h == 0 {
                    return None;
                }
                let cmd = self.backend.command_queue().new_command_buffer();
                let device = self.backend.device();

                // Single swapchain pass (0 backdrop texture renders, 0 blur rebuilds).
                {
                    let pass = RenderPassDescriptor::new();
                    let att = pass.color_attachments().object_at(0).expect("att 0");
                    att.set_texture(Some(swap_tex));
                    att.set_load_action(MTLLoadAction::Clear);
                    att.set_store_action(MTLStoreAction::Store);
                    att.set_clear_color(clear);
                    let enc = cmd.new_render_command_encoder(pass);
                    Self::set_viewport(enc, swap_w, swap_h);
                    for batch in self.backdrop_cache.iter_batches() {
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
                            (swap_w, swap_h),
                            None,
                            1,
                        );
                    }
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
                            (swap_w, swap_h),
                            Some((glass, &layers.backdrop_tex, uv_scale)),
                            1,
                        );
                    }
                    enc.end_encoding();
                }

                cmd.present_drawable(drawable);
                cmd.commit();
                Some((cmd.to_owned(), swap_w, swap_h))
            });

            if let Some((cmd, swap_w, swap_h)) = committed {
                self.vertex_ring.track_command_buffer(&cmd);
                self.frames_presented += 1;
                self.stats.last_path = "metal_overlay_glass";
                self.stats.backdrop_cache_hits += 1;
                self.stats.damage_pixels = damage_px;
                self.stats.total_pixels = u64::from(swap_w) * u64::from(swap_h);
            }
        }
    }
}
