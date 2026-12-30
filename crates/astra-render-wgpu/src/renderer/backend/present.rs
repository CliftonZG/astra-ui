//! Frame submission, direct-to-swapchain fast path, lazy offscreen layer lifecycle,
//! and incremental glyph-atlas upload for [`WgpuBackend`].

use super::batches::ClipRange;
use super::WgpuBackend;
use astra_render::{LayerLifecycle, Rect};
use web_time::{Duration, Instant};

const LAYER_LIFECYCLE: LayerLifecycle = LayerLifecycle {
    reclaim_idle: Duration::from_secs(15),
    shrink_idle: Duration::from_secs(60),
    shrink_step: 256,
    grow_step: 512,
    shrink_area_pct: 75,
};

impl WgpuBackend {
    pub(super) fn swap_view(&self, frame: &wgpu::SurfaceTexture) -> wgpu::TextureView {
        frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.target_format),
            ..Default::default()
        })
    }

    /// Present the ordered UI list. Glass samples the underlying scene and requires a
    /// complete backdrop refresh when that scene may have changed.
    pub fn present_ui(&mut self, damage: Option<Rect>) {
        if let Some(rect) = damage.filter(|_| {
            self.frames_presented > 0
                && !self.surface_dirty
                && self.overlay_glass_batches.is_empty()
        }) {
            self.present_overlay_partial(&[rect]);
        } else {
            self.present_full_backdrop();
        }
    }

    /// Re-present the current frame into a readable swapchain texture on explicit request.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn capture_framebuffer(&mut self) -> Result<astra_render_software::RgbaCanvas, String> {
        self.capture = Some(Err("no drawable was available for the screenshot".into()));
        self.present_full_backdrop();
        self.capture
            .take()
            .ok_or("screenshot request was cancelled")?
    }

    pub(super) fn finish_present(&mut self, frame: wgpu::SurfaceTexture) {
        #[cfg(not(target_arch = "wasm32"))]
        if self.capture.is_some() {
            self.capture = Some(crate::readback::copy_rgba(&self.gpu, &frame.texture));
        }
        frame.present();
    }

    /// Returns `Some(remaining)` when offscreen layers were allocated for Liquid Glass but
    /// glass is no longer active, so the worker thread can release them once idle cooldown elapses.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn time_until_layer_reclaim(&self) -> Option<Duration> {
        LAYER_LIFECYCLE.time_until_reclaim(
            self.layers.is_some(),
            !self.overlay_glass_batches.is_empty(),
            self.last_glass_used_at,
        )
    }

    /// Drops idle offscreen layer textures and the Kawase blur pyramid, then waits for any
    /// in-flight GPU work on the background render thread to retire so Metal/Vulkan immediately
    /// frees the backing VRAM heaps.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn reclaim_idle_layers(&mut self) {
        if self.time_until_layer_reclaim() == Some(Duration::ZERO) {
            self.layers = None;
            self.layers_backdrop_valid = false;
            self.layers_uv_size = (0, 0);
            self.last_glass_used_at = None;
            if let Some(glass) = self.glass.as_mut() {
                glass.drop_pyramid();
            }
            self.gpu.device.poll(wgpu::Maintain::Wait);
        }
    }

    /// Non-blocking poll run shortly after frames go quiet so Metal/Vulkan reaps completed
    /// command buffers and transient staging pools instead of holding them while idle.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn poll_idle_reclaim(&mut self) {
        self.gpu.device.poll(wgpu::Maintain::Poll);
    }

    /// Returns `Some(remaining)` when an active `LayerSurfaceCache` (glass currently open) is
    /// oversized relative to the current viewport and scheduled to shrink.
    pub(super) fn time_until_layer_shrink(&self) -> Option<Duration> {
        let layers = self.layers.as_ref()?;
        LAYER_LIFECYCLE.time_until_shrink(
            (layers.width, layers.height),
            (self.config.width, self.config.height),
            !self.overlay_glass_batches.is_empty(),
            self.surface_dirty,
            self.last_resize_at,
        )
    }

    /// Shrinks oversized active glass offscreen layer textures while idle.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn shrink_layers_if_due(&mut self) {
        if self.time_until_layer_shrink() == Some(Duration::ZERO) {
            self.refresh_backdrop_if_cached();
            self.present_full_backdrop();
        }
    }

    fn refresh_backdrop_if_cached(&mut self) {
        if !self.backdrop_cache.is_empty() {
            self.submit_cached_backdrop();
        }
    }

    fn sync_surface_if_dirty(&mut self) {
        if self.surface_dirty && self.config.width > 0 && self.config.height > 0 {
            self.surface_dirty = false;
            self.surface.configure(&self.gpu.device, &self.config);
        }
    }

    /// Full frame path: uses the zero-copy direct-to-swapchain path when no Liquid Glass
    /// overlay is active, or lazily allocates offscreen layers when glass is present.
    pub fn present_full_backdrop(&mut self) {
        if crate::window_chrome::is_in_fullscreen_transition() {
            return;
        }
        self.sync_surface_if_dirty();
        self.drain_pending_video_frames();
        self.upload_atlas_if_dirty();
        self.bd_scratch.flatten(&self.backdrop_batches);
        self.ov_pre_scratch.flatten(&self.overlay_pre_batches);
        self.ov_scratch.flatten(&self.overlay_batches);
        self.backdrop_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.bd_scratch.verts);
        self.backdrop_vbuf_atlas_epoch = self.text_engine.atlas_epoch();
        self.overlay_pre_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_pre_scratch.verts);
        self.overlay_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_scratch.verts);
        self.last_quad_count = (self.bd_scratch.verts.len()
            + self.ov_pre_scratch.verts.len()
            + self.ov_scratch.verts.len())
            / 6;

        if self.overlay_glass_batches.is_empty() {
            self.layers_backdrop_valid = false;
            self.present_direct_to_swapchain(true, &[]);
        } else {
            self.last_glass_used_at = Some(Instant::now());
            self.ensure_layers(true);
            self.present_layers_full();
            self.layers_backdrop_valid = true;
        }
    }

    /// Partial-damage overlay fast path (e.g. blinking caret or ambient progress bar).
    /// Replays retained GPU `backdrop_vbuf` directly to the swapchain when no glass is active
    /// (zero offscreen VRAM, zero backdrop re-upload), or composites via `LayerSurfaceCache`
    /// with 0 Kawase blur rebuilds when glass is open.
    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        if crate::window_chrome::is_in_fullscreen_transition() {
            return;
        }
        let cfg_size = (self.config.width, self.config.height);
        let physical_rects: Vec<(u32, u32, u32, u32)> = damage_rects
            .iter()
            .filter_map(|r| self.clamp_scissor_to(*r, cfg_size))
            .collect();
        if physical_rects.is_empty() {
            return;
        }

        if !self.overlay_glass_batches.is_empty() {
            if self.layers.is_none()
                || !self.layers_backdrop_valid
                || self.time_until_layer_shrink() == Some(Duration::ZERO)
            {
                self.refresh_backdrop_if_cached();
                self.present_full_backdrop();
                return;
            }
            self.last_glass_used_at = Some(Instant::now());
            self.sync_surface_if_dirty();
            if self.ensure_layers(false) {
                self.refresh_backdrop_if_cached();
                self.present_full_backdrop();
                return;
            }
            self.upload_atlas_if_dirty();
            self.ov_pre_scratch.flatten(&self.overlay_pre_batches);
            self.ov_scratch.flatten(&self.overlay_batches);
            self.overlay_pre_vbuf
                .upload(&self.gpu.device, &self.gpu.queue, &self.ov_pre_scratch.verts);
            self.overlay_vbuf
                .upload(&self.gpu.device, &self.gpu.queue, &self.ov_scratch.verts);
            self.last_quad_count =
                (self.ov_pre_scratch.verts.len() + self.ov_scratch.verts.len()) / 6;
            self.present_layers_partial(damage_rects, &physical_rects);
            return;
        }

        // Direct-to-swapchain overlay path (no offscreen layers allocated).
        self.sync_surface_if_dirty();
        self.drain_pending_video_frames();
        if self.text_engine.atlas_epoch() != self.backdrop_vbuf_atlas_epoch {
            self.refresh_backdrop_if_cached();
            self.present_full_backdrop();
            return;
        }
        self.upload_atlas_if_dirty();
        self.ov_pre_scratch.update(
            &self.overlay_pre_batches,
            &self.gpu,
            &mut self.overlay_pre_vbuf,
        );
        self.ov_scratch
            .update(&self.overlay_batches, &self.gpu, &mut self.overlay_vbuf);
        self.last_quad_count = (self.ov_pre_scratch.verts.len() + self.ov_scratch.verts.len()) / 6;
        self.present_direct_to_swapchain(false, &physical_rects);
    }

    fn present_direct_to_swapchain(
        &mut self,
        is_full_backdrop: bool,
        physical_damage: &[(u32, u32, u32, u32)],
    ) {
        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let target_size = (
            self.config.width.min(frame.texture.width()),
            self.config.height.min(frame.texture.height()),
        );
        if target_size.0 == 0 || target_size.1 == 0 {
            return;
        }
        let swap_view = self.swap_view(&frame);
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("astra-direct-encoder"),
            });

        // Single render pass for backdrop + pre-glass geometry; then replay post-glass geometry
        // and images in exact interleaved painter order (zero offscreen textures, zero copies).
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-direct-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &swap_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_ranges(
                &mut pass,
                self.backdrop_vbuf.buffer(),
                &self.bd_scratch.ranges,
                target_size,
            );
            self.draw_ranges(
                &mut pass,
                self.overlay_pre_vbuf.buffer(),
                &self.ov_pre_scratch.ranges,
                target_size,
            );
        }

        let overlay_img_draws = if !self.overlay_image_batches.is_empty() {
            if let Some(pipe) = self.image_pipeline.as_mut() {
                pipe.upload_batches(
                    &self.gpu.device,
                    &self.gpu.queue,
                    &self.overlay_image_batches,
                )
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        self.record_ordered_ops(
            &mut encoder,
            &swap_view,
            target_size,
            &self.overlay_post_order,
            super::layers_pass::OrderedPhaseData {
                geom_vbuf: self.overlay_vbuf.buffer(),
                geom_ranges: &self.ov_scratch.ranges,
                img_batches: &self.overlay_image_batches,
                img_draws: &overlay_img_draws,
                label: "astra-direct-overlay-pass",
            },
        );
        self.render_overlay_videos(&mut encoder, &swap_view, target_size);

        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        self.finish_present(frame);
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (target_size.0 as u64) * (target_size.1 as u64);
        self.frames_presented += 1;
        self.stats.overlay_vertices = self.ov_scratch.verts.len();
        self.stats.total_pixels = total_px;
        if is_full_backdrop {
            self.stats.last_path = "direct_swapchain";
            self.stats.full_backdrop_renders += 1;
            self.stats.damage_pixels = total_px;
        } else {
            self.stats.last_path = "direct_overlay";
            self.stats.backdrop_cache_hits += 1;
            self.stats.damage_pixels = physical_damage
                .iter()
                .map(|&(_, _, w, h)| (w as u64) * (h as u64))
                .sum();
        }
    }

    pub(super) fn draw_damaged_ranges<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        buf: &'a wgpu::Buffer,
        ranges: &[ClipRange],
        damage_rects: &[Rect],
        target_size: (u32, u32),
    ) {
        if ranges.is_empty() || target_size.0 == 0 || target_size.1 == 0 {
            return;
        }
        pass.set_viewport(0.0, 0.0, target_size.0 as f32, target_size.1 as f32, 0.0, 1.0);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.atlas_bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(..));
        for &dmg in damage_rects {
            for &(batch_clip, start, count) in ranges {
                if count == 0 {
                    continue;
                }
                let effective = match batch_clip {
                    Some(clip) => match dmg.intersect(clip) {
                        Some(r) => r,
                        None => continue,
                    },
                    None => dmg,
                };
                if let Some((sx, sy, sw, sh)) = self.clamp_scissor_to(effective, target_size) {
                    pass.set_scissor_rect(sx, sy, sw, sh);
                    pass.draw(start..start + count, 0..1);
                }
            }
        }
    }

    pub(super) fn draw_ranges<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        buf: &'a wgpu::Buffer,
        ranges: &[ClipRange],
        target_size: (u32, u32),
    ) {
        if ranges.is_empty() || target_size.0 == 0 || target_size.1 == 0 {
            return;
        }
        pass.set_viewport(0.0, 0.0, target_size.0 as f32, target_size.1 as f32, 0.0, 1.0);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.atlas_bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(..));
        for &(clip, start, count) in ranges {
            if count == 0 {
                continue;
            }
            if let Some(rect) = clip {
                let Some((sx, sy, sw, sh)) = self.clamp_scissor_to(rect, target_size) else {
                    continue;
                };
                pass.set_scissor_rect(sx, sy, sw, sh);
            } else {
                pass.set_scissor_rect(0, 0, target_size.0, target_size.1);
            }
            pass.draw(start..start + count, 0..1);
        }
    }

    fn upload_atlas_if_dirty(&mut self) {
        let Some(rect) = self.text_engine.atlas().dirty_rect() else {
            return;
        };
        let atlas = self.text_engine.atlas();
        let w = atlas.width();
        let start = (rect.y as usize) * (w as usize) + (rect.x as usize);
        let slice = &atlas.pixels()[start..];
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: rect.x,
                    y: rect.y,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            slice,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w),
                rows_per_image: Some(rect.height),
            },
            wgpu::Extent3d {
                width: rect.width,
                height: rect.height,
                depth_or_array_layers: 1,
            },
        );
        self.text_engine.atlas_mut().clear_dirty();
    }

    pub(super) fn clamp_scissor_to(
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
        if w == 0 || h == 0 {
            None
        } else {
            Some((x0, y0, w, h))
        }
    }
}
