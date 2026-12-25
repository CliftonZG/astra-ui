//! Frame submission, partial-damage overlay compositing, and atlas upload for [`WgpuBackend`].

use super::WgpuBackend;
use crate::glass::GlassPassTargets;
use crate::gpu_cache::LayerSurfaceCache;
use crate::tessellator::{DrawBatch, Vertex};
use astra_render::Rect;

type ClipRange = (Option<Rect>, u32, u32);

/// Reusable per-layer flatten scratch buffers so steady-state frames avoid heap allocations.
#[derive(Default)]
pub(super) struct BatchScratch {
    pub(super) verts: Vec<Vertex>,
    pub(super) ranges: Vec<ClipRange>,
}

impl BatchScratch {
    fn flatten(&mut self, batches: &[DrawBatch]) {
        self.verts.clear();
        self.ranges.clear();
        for batch in batches {
            let start = self.verts.len() as u32;
            let count = batch.vertices.len() as u32;
            self.verts.extend_from_slice(&batch.vertices);
            self.ranges.push((batch.clip, start, count));
        }
    }
}

const LAYER_SHRINK_IDLE: std::time::Duration = std::time::Duration::from_secs(60);

impl WgpuBackend {
    /// Returns `Some(remaining)` when `LayerSurfaceCache` is oversized relative to the current
    /// viewport (`< 75%` area) and scheduled to shrink once [`LAYER_SHRINK_IDLE`] elapses.
    pub(super) fn time_until_layer_shrink(&self) -> Option<std::time::Duration> {
        let (width, height) = (self.config.width, self.config.height);
        if width == 0 || height == 0 || self.surface_dirty {
            return None;
        }
        let target_w = width.div_ceil(256) * 256;
        let target_h = height.div_ceil(256) * 256;
        let backing_px = (self.layers.width as u64) * (self.layers.height as u64);
        let active_px = (width as u64) * (height as u64);
        if (target_w < self.layers.width || target_h < self.layers.height)
            && active_px * 100 < backing_px * 75
        {
            Some(LAYER_SHRINK_IDLE.saturating_sub(self.last_resize_at.elapsed()))
        } else {
            None
        }
    }

    /// Shrinks oversized offscreen layer textures while idle and re-populates `backdrop_tex` /
    /// `composed_tex` from retained cached backdrop nodes without requiring a new UI frame.
    pub(super) fn shrink_layers_if_due(&mut self) {
        if self.time_until_layer_shrink() == Some(std::time::Duration::ZERO) {
            self.submit_cached_backdrop();
            self.present_full_backdrop();
        }
    }

    fn sync_surface_if_dirty(&mut self, allow_shrink: bool) {
        let (width, height) = (self.config.width, self.config.height);
        if width == 0 || height == 0 {
            return;
        }
        let target_w = width.div_ceil(256) * 256;
        let target_h = height.div_ceil(256) * 256;
        let should_shrink =
            allow_shrink && self.time_until_layer_shrink() == Some(std::time::Duration::ZERO);

        if !self.surface_dirty && !should_shrink {
            return;
        }
        if self.surface_dirty {
            self.surface_dirty = false;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        // Grow-only during active resizing (512px steps halve realloc churn during drag-resize);
        // shrink after 60s settled below 75% of backing area. Dropping the old `LayerSurfaceCache`
        // lets `wgpu` release Metal/Vulkan textures safely once in-flight command buffers retire
        // (calling `.destroy()` early while a prior frame is still in flight corrupts frames).
        let need_grow = width > self.layers.width || height > self.layers.height;
        if need_grow || should_shrink {
            let (next_w, next_h) = if need_grow {
                (
                    width.max(self.layers.width).div_ceil(512) * 512,
                    height.max(self.layers.height).div_ceil(512) * 512,
                )
            } else {
                (target_w, target_h)
            };
            self.layers = LayerSurfaceCache::new(
                &self.gpu.device,
                &self.layer_bgl,
                &self.layer_sampler,
                next_w,
                next_h,
                self.config.format,
            );
            self.glass
                .resize(&self.gpu.device, self.config.format, next_w, next_h);
        }
        let u_max = (width as f32 / self.layers.width.max(1) as f32).clamp(0.0, 1.0);
        let v_max = (height as f32 / self.layers.height.max(1) as f32).clamp(0.0, 1.0);
        let verts = super::init::fullscreen_blit_vertices(u_max, v_max);
        self.gpu
            .queue
            .write_buffer(&self.blit_vbuf, 0, bytemuck::cast_slice(&verts));
    }

    /// Full frame path: rebuilds `backdrop_tex`, copies to `composed_tex`, renders overlay, presents.
    pub fn present_full_backdrop(&mut self) {
        if crate::window_chrome::is_in_fullscreen_transition() {
            return;
        }
        self.sync_surface_if_dirty(true);
        self.upload_atlas_if_dirty();
        self.bd_scratch.flatten(&self.backdrop_batches);
        self.ov_pre_scratch.flatten(&self.overlay_pre_batches);
        self.ov_scratch.flatten(&self.overlay_batches);
        self.backdrop_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.bd_scratch.verts);
        self.overlay_pre_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_pre_scratch.verts);
        self.overlay_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_scratch.verts);
        self.last_quad_count = (self.bd_scratch.verts.len()
            + self.ov_pre_scratch.verts.len()
            + self.ov_scratch.verts.len())
            / 6;

        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let swap_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("astra-full-encoder"),
            });

        // 1. Render backdrop into retained offscreen texture.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-backdrop-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.backdrop_view,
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
            self.draw_ranges(&mut pass, self.backdrop_vbuf.buffer(), &self.bd_scratch.ranges);
        }

        // 2. Copy retained backdrop -> composed layer & mark cached glass blur pyramid dirty.
        self.glass.mark_blur_dirty();
        encoder.copy_texture_to_texture(
            self.layers.backdrop_tex.as_image_copy(),
            self.layers.composed_tex.as_image_copy(),
            wgpu::Extent3d {
                width: self.config.width.min(self.layers.width),
                height: self.config.height.min(self.layers.height),
                depth_or_array_layers: 1,
            },
        );

        // 3. Draw pre-glass overlay UI (e.g., soft shadows underneath glass cards).
        if !self.ov_pre_scratch.verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-overlay-pre-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_ranges(&mut pass, self.overlay_pre_vbuf.buffer(), &self.ov_pre_scratch.ranges);
        }

        // 4. Draw frosted / Liquid Glass backdrop surfaces (rebuilding Kawase pyramid only if needed).
        if !self.overlay_glass_batches.is_empty() {
            self.glass.rebuild_blur_if_needed(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &self.layers.backdrop_view,
                self.layers.width,
                self.layers.height,
            );
            let full_scissor = [(None, 0, 0, self.config.width, self.config.height)];
            self.glass.draw_glass_pass(
                &self.gpu,
                &mut encoder,
                GlassPassTargets {
                    backdrop_view: &self.layers.backdrop_view,
                    target_view: &self.layers.composed_view,
                },
                &self.overlay_glass_batches,
                &full_scissor,
            );
        }

        // 5. Draw overlay UI text/controls and images on top of composed layer.
        if !self.ov_scratch.verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_ranges(&mut pass, self.overlay_vbuf.buffer(), &self.ov_scratch.ranges);
        }
        if !self.overlay_image_batches.is_empty() {
            let draws = self.image_pipeline.upload_batches(
                &self.gpu.device,
                &self.gpu.queue,
                &self.overlay_image_batches,
            );
            if !draws.is_empty() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("astra-overlay-image-pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.layers.composed_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                for (batch_idx, tex_id, byte_offset, vert_count) in draws {
                    if let Some(clip) = self.overlay_image_batches[batch_idx].clip {
                        let Some((sx, sy, sw, sh)) = self.clamp_scissor(clip) else {
                            continue;
                        };
                        pass.set_scissor_rect(sx, sy, sw, sh);
                    } else {
                        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                    }
                    self.image_pipeline.draw_uploaded_batch(
                        &mut pass,
                        tex_id,
                        byte_offset,
                        vert_count,
                    );
                }
            }
        }

        // 6. Present composed texture to swapchain.
        let swap_size = (frame.texture.width(), frame.texture.height());
        self.blit_composed_to_swapchain(&mut encoder, &swap_view, swap_size);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        // Non-blocking reclaim of completed Metal staging buffers / command pools.
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "full_backdrop";
        self.stats.full_backdrop_renders += 1;
        self.stats.overlay_vertices = self.ov_scratch.verts.len();
        self.stats.damage_pixels = total_px;
        self.stats.total_pixels = total_px;
    }

    /// Partial-damage fast path (e.g., blinking caret): zero backdrop work, sub-rect DMA restore,
    /// and hardware scissored overlay draw directly into the cached `composed_tex`.
    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        if self.time_until_layer_shrink() == Some(std::time::Duration::ZERO) {
            // Promote this single frame so oversized `LayerSurfaceCache` textures actually
            // shrink even when only continuous `OverlayPartial` animations (e.g. Ambient bar) run.
            self.submit_cached_backdrop();
            self.present_full_backdrop();
            return;
        }
        let mut damage_px: u64 = 0;
        let physical_rects: Vec<(u32, u32, u32, u32)> = damage_rects
            .iter()
            .filter_map(|r| self.clamp_scissor(*r))
            .collect();
        if physical_rects.is_empty() || crate::window_chrome::is_in_fullscreen_transition() {
            return;
        }

        self.sync_surface_if_dirty(false);
        self.upload_atlas_if_dirty();
        self.ov_pre_scratch.flatten(&self.overlay_pre_batches);
        self.ov_scratch.flatten(&self.overlay_batches);
        self.overlay_pre_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_pre_scratch.verts);
        self.overlay_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &self.ov_scratch.verts);
        self.last_quad_count =
            (self.ov_pre_scratch.verts.len() + self.ov_scratch.verts.len()) / 6;

        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.gpu.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let swap_view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("astra-partial-encoder"),
            });

        // 1. Restore exact backdrop pixels only inside damaged sub-rects.
        for &(sx, sy, sw, sh) in &physical_rects {
            damage_px += (sw as u64) * (sh as u64);
            let mut src = self.layers.backdrop_tex.as_image_copy();
            src.origin = wgpu::Origin3d { x: sx, y: sy, z: 0 };
            let mut dst = self.layers.composed_tex.as_image_copy();
            dst.origin = wgpu::Origin3d { x: sx, y: sy, z: 0 };
            encoder.copy_texture_to_texture(
                src,
                dst,
                wgpu::Extent3d {
                    width: sw,
                    height: sh,
                    depth_or_array_layers: 1,
                },
            );
        }

        // 2a. Draw pre-glass overlay UI (shadows underneath glass), strictly scissored.
        if !self.ov_pre_scratch.verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-partial-overlay-pre-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_damaged_ranges(
                &mut pass,
                self.overlay_pre_vbuf.buffer(),
                &self.ov_pre_scratch.ranges,
                damage_rects,
            );
        }

        // 2b. Draw frosted / Liquid Glass overlay quads (0 blur passes when backdrop cache is valid).
        if !self.overlay_glass_batches.is_empty() {
            self.glass.rebuild_blur_if_needed(
                &self.gpu.device,
                &self.gpu.queue,
                &mut encoder,
                &self.layers.backdrop_view,
                self.layers.width,
                self.layers.height,
            );
            let glass_scissors: Vec<(Option<Rect>, u32, u32, u32, u32)> = physical_rects
                .iter()
                .map(|&(sx, sy, sw, sh)| (None, sx, sy, sw, sh))
                .collect();
            self.glass.draw_glass_pass(
                &self.gpu,
                &mut encoder,
                GlassPassTargets {
                    backdrop_view: &self.layers.backdrop_view,
                    target_view: &self.layers.composed_view,
                },
                &self.overlay_glass_batches,
                &glass_scissors,
            );
        }

        // 3. Redraw only overlay vertices, scissored strictly to (damage_rect ∩ batch_clip).
        if !self.ov_scratch.verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-partial-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.layers.composed_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_damaged_ranges(
                &mut pass,
                self.overlay_vbuf.buffer(),
                &self.ov_scratch.ranges,
                damage_rects,
            );
        }

        // 4. Present cached composed texture to swapchain (single 6-vertex blit).
        let swap_size = (frame.texture.width(), frame.texture.height());
        self.blit_composed_to_swapchain(&mut encoder, &swap_view, swap_size);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        // Non-blocking reclaim of completed Metal staging buffers / command pools.
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "overlay_partial";
        self.stats.backdrop_cache_hits += 1;
        self.stats.overlay_vertices = self.ov_scratch.verts.len();
        self.stats.damage_pixels = damage_px;
        self.stats.total_pixels = total_px;
    }

    fn draw_damaged_ranges<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        buf: &'a wgpu::Buffer,
        ranges: &[ClipRange],
        damage_rects: &[Rect],
    ) {
        pass.set_viewport(
            0.0,
            0.0,
            self.config.width.min(self.layers.width) as f32,
            self.config.height.min(self.layers.height) as f32,
            0.0,
            1.0,
        );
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
                if let Some((sx, sy, sw, sh)) = self.clamp_scissor(effective) {
                    pass.set_scissor_rect(sx, sy, sw, sh);
                    pass.draw(start..start + count, 0..1);
                }
            }
        }
    }

    fn draw_ranges<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        buf: &'a wgpu::Buffer,
        ranges: &[ClipRange],
    ) {
        if ranges.is_empty() {
            return;
        }
        pass.set_viewport(
            0.0,
            0.0,
            self.config.width.min(self.layers.width) as f32,
            self.config.height.min(self.layers.height) as f32,
            0.0,
            1.0,
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.atlas_bind_group, &[]);
        pass.set_vertex_buffer(0, buf.slice(..));
        for &(clip, start, count) in ranges {
            if count == 0 {
                continue;
            }
            if let Some(rect) = clip {
                let Some((sx, sy, sw, sh)) = self.clamp_scissor(rect) else {
                    continue;
                };
                pass.set_scissor_rect(sx, sy, sw, sh);
            } else {
                pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
            }
            pass.draw(start..start + count, 0..1);
        }
    }

    fn blit_composed_to_swapchain(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        swap_size: (u32, u32),
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-swapchain-blit"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: swap_view,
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
        pass.set_pipeline(&self.blit_pipeline);
        pass.set_bind_group(0, &self.layers.composed_bind_group, &[]);
        pass.set_scissor_rect(
            0,
            0,
            self.config.width.min(swap_size.0),
            self.config.height.min(swap_size.1),
        );
        pass.set_vertex_buffer(0, self.blit_vbuf.slice(..));
        pass.draw(0..6, 0..1);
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

    fn clamp_scissor(&self, clip: Rect) -> Option<(u32, u32, u32, u32)> {
        let max_w = self.config.width;
        let max_h = self.config.height;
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
