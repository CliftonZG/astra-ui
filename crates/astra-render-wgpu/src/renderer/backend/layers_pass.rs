//! Offscreen `LayerSurfaceCache` + Dual Kawase Liquid Glass compositing passes for [`WgpuBackend`].
//!
//! Only engaged on frames that contain active `GlassBatch`es; ordinary frames bypass offscreen
//! targets entirely via the direct-to-swapchain fast path in `present.rs`.

use super::WgpuBackend;
use crate::glass::{GlassPassTargets, GlassPipeline};
use crate::gpu_cache::LayerSurfaceCache;
use astra_render::Rect;
use std::time::Duration;

impl WgpuBackend {
    fn resize_or_init_glass(&mut self, width: u32, height: u32) {
        if let Some(glass) = self.glass.as_mut() {
            glass.resize(&self.gpu.device, self.config.format, width, height);
        } else {
            self.glass = Some(GlassPipeline::new(
                &self.gpu.device,
                self.config.format,
                width,
                height,
            ));
        }
    }

    /// Lazily creates or resizes `self.layers` for active Liquid Glass frames.
    /// Returns `true` if `self.layers` was freshly allocated or resized (so callers know
    /// `backdrop_tex` must be populated via a full backdrop pass).
    pub(super) fn ensure_layers(&mut self, allow_shrink: bool) -> bool {
        let (width, height) = (self.config.width, self.config.height);
        if width == 0 || height == 0 {
            return false;
        }
        let target_w = width.div_ceil(256) * 256;
        let target_h = height.div_ceil(256) * 256;
        let should_shrink =
            allow_shrink && self.time_until_layer_shrink() == Some(Duration::ZERO);

        let reallocated = match self.layers.as_ref() {
            None => {
                self.layers = Some(LayerSurfaceCache::new(
                    &self.gpu.device,
                    &self.layer_bgl,
                    &self.layer_sampler,
                    target_w,
                    target_h,
                    self.config.format,
                ));
                self.resize_or_init_glass(target_w, target_h);
                self.layers_backdrop_valid = false;
                true
            }
            Some(layers) => {
                let need_grow = width > layers.width || height > layers.height;
                if need_grow || should_shrink {
                    let (next_w, next_h) = if need_grow {
                        (
                            width.max(layers.width).div_ceil(512) * 512,
                            height.max(layers.height).div_ceil(512) * 512,
                        )
                    } else {
                        (target_w, target_h)
                    };
                    self.layers = Some(LayerSurfaceCache::new(
                        &self.gpu.device,
                        &self.layer_bgl,
                        &self.layer_sampler,
                        next_w,
                        next_h,
                        self.config.format,
                    ));
                    self.resize_or_init_glass(next_w, next_h);
                    self.layers_backdrop_valid = false;
                    true
                } else {
                    false
                }
            }
        };

        if self.blit_pipeline.is_none() {
            self.blit_pipeline = Some(super::init::create_blit_pipeline(
                &self.gpu.device,
                &self.layer_bgl,
                self.config.format,
            ));
        }

        if reallocated || self.layers_uv_size != (width, height) {
            if let Some(layers) = self.layers.as_ref() {
                let u_max = (width as f32 / layers.width.max(1) as f32).clamp(0.0, 1.0);
                let v_max = (height as f32 / layers.height.max(1) as f32).clamp(0.0, 1.0);
                let verts = super::init::fullscreen_blit_vertices(u_max, v_max);
                self.gpu
                    .queue
                    .write_buffer(&self.blit_vbuf, 0, bytemuck::cast_slice(&verts));
                self.layers_uv_size = (width, height);
            }
        }
        reallocated
    }

    /// Full offscreen path: renders `backdrop_tex`, copies to `composed_tex`, runs Kawase blur +
    /// Liquid Glass, draws overlay UI & images, then blits `composed_tex` to the swapchain.
    pub(super) fn present_layers_full(&mut self) {
        let Some(layers) = self.layers.as_ref() else {
            return;
        };
        let layer_size = (layers.width, layers.height);
        let draw_size = (
            self.config.width.min(layer_size.0),
            self.config.height.min(layer_size.1),
        );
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

        // Upload both backdrop and overlay image batches once into non-overlapping vbuf slices
        // so Step 5 never overwrites Step 1b's vertices before `queue.submit`.
        let backdrop_img_count = self.backdrop_image_batches.len();
        let (backdrop_img_draws, overlay_img_draws) = if !self.backdrop_image_batches.is_empty()
            || !self.overlay_image_batches.is_empty()
        {
            let mut combined =
                Vec::with_capacity(backdrop_img_count + self.overlay_image_batches.len());
            combined.extend(self.backdrop_image_batches.iter().cloned());
            combined.extend(self.overlay_image_batches.iter().cloned());
            let all_draws = if let Some(pipe) = self.image_pipeline.as_mut() {
                pipe.upload_batches(&self.gpu.device, &self.gpu.queue, &combined)
            } else {
                Vec::new()
            };
            let mut bd = Vec::new();
            let mut ov = Vec::new();
            for (idx, tex_id, byte_offset, vert_count) in all_draws {
                if idx < backdrop_img_count {
                    bd.push((idx, tex_id, byte_offset, vert_count));
                } else {
                    ov.push((idx - backdrop_img_count, tex_id, byte_offset, vert_count));
                }
            }
            (bd, ov)
        } else {
            (Vec::new(), Vec::new())
        };

        // 1. Render backdrop into retained offscreen texture.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-backdrop-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &layers.backdrop_view,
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
                draw_size,
            );
        }

        // 1b. Render pre-glass geometry & backdrop images in exact interleaved painter order
        // (parent backgrounds -> child backdrop images -> scrims -> glass).
        if let Some(layers) = self.layers.as_ref() {
            self.record_ordered_ops(
                &mut encoder,
                &layers.backdrop_view,
                draw_size,
                &self.overlay_pre_order,
                OrderedPhaseData {
                    geom_vbuf: self.overlay_pre_vbuf.buffer(),
                    geom_ranges: &self.ov_pre_scratch.ranges,
                    img_batches: &self.backdrop_image_batches,
                    img_draws: &backdrop_img_draws,
                    label: "astra-backdrop-pre-pass",
                },
            );
        }

        // 2. Copy retained backdrop -> composed layer & mark cached glass blur pyramid dirty.
        if let Some(glass) = self.glass.as_mut() {
            glass.mark_blur_dirty();
        }
        if let Some(layers) = self.layers.as_ref() {
            encoder.copy_texture_to_texture(
                layers.backdrop_tex.as_image_copy(),
                layers.composed_tex.as_image_copy(),
                wgpu::Extent3d {
                    width: draw_size.0,
                    height: draw_size.1,
                    depth_or_array_layers: 1,
                },
            );
        }

        // 4. Draw frosted / Liquid Glass backdrop surfaces (rebuilding Kawase pyramid only if needed).
        if !self.overlay_glass_batches.is_empty() {
            if let (Some(glass), Some(layers)) = (self.glass.as_mut(), self.layers.as_ref()) {
                glass.rebuild_blur_if_needed(
                    &self.gpu.device,
                    &self.gpu.queue,
                    &mut encoder,
                    &layers.backdrop_view,
                    layer_size.0,
                    layer_size.1,
                );
                let full_scissor = [(None, 0, 0, draw_size.0, draw_size.1)];
                glass.draw_glass_pass_nested(
                    &self.gpu,
                    &mut encoder,
                    GlassPassTargets {
                        backdrop_view: &layers.backdrop_view,
                        target_view: &layers.composed_view,
                        viewport: draw_size,
                    },
                    &layers.composed_tex,
                    &self.overlay_glass_batches,
                    &full_scissor,
                );
            }
        }

        // 5. Draw overlay UI text/controls and images in exact interleaved painter order.
        if let Some(layers) = self.layers.as_ref() {
            self.record_ordered_ops(
                &mut encoder,
                &layers.composed_view,
                draw_size,
                &self.overlay_post_order,
                OrderedPhaseData {
                    geom_vbuf: self.overlay_vbuf.buffer(),
                    geom_ranges: &self.ov_scratch.ranges,
                    img_batches: &self.overlay_image_batches,
                    img_draws: &overlay_img_draws,
                    label: "astra-overlay-pass",
                },
            );
        }
        if let Some(view) = self.layers.as_ref().map(|l| l.composed_view.clone()) {
            self.render_overlay_videos(&mut encoder, &view, draw_size);
        }

        // 6. Present composed texture to swapchain.
        let swap_size = (frame.texture.width(), frame.texture.height());
        self.blit_composed_to_swapchain(&mut encoder, &swap_view, swap_size);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (layer_size.0 as u64) * (layer_size.1 as u64);
        self.frames_presented += 1;
        self.stats.last_path = "full_backdrop";
        self.stats.full_backdrop_renders += 1;
        self.stats.overlay_vertices = self.ov_scratch.verts.len();
        self.stats.damage_pixels = total_px;
        self.stats.total_pixels = total_px;
    }

    /// Partial-damage offscreen path while Liquid Glass is open: sub-rect DMA restore from
    /// `backdrop_tex` -> `composed_tex`, zero blur rebuilds, and scissored overlay draw.
    pub(super) fn present_layers_partial(
        &mut self,
        damage_rects: &[Rect],
        physical_rects: &[(u32, u32, u32, u32)],
    ) {
        let Some(layers) = self.layers.as_ref() else {
            return;
        };
        let layer_size = (layers.width, layers.height);
        let draw_size = (
            self.config.width.min(layer_size.0),
            self.config.height.min(layer_size.1),
        );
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
        let mut damage_px: u64 = 0;
        for &(sx, sy, sw, sh) in physical_rects {
            damage_px += (sw as u64) * (sh as u64);
            let mut src = layers.backdrop_tex.as_image_copy();
            src.origin = wgpu::Origin3d { x: sx, y: sy, z: 0 };
            let mut dst = layers.composed_tex.as_image_copy();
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
                    view: &layers.composed_view,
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
                draw_size,
            );
        }

        // 2b. Draw frosted / Liquid Glass overlay quads (0 blur passes when backdrop cache is valid).
        if !self.overlay_glass_batches.is_empty() {
            if let Some(glass) = self.glass.as_mut() {
                glass.rebuild_blur_if_needed(
                    &self.gpu.device,
                    &self.gpu.queue,
                    &mut encoder,
                    &layers.backdrop_view,
                    layer_size.0,
                    layer_size.1,
                );
                let glass_scissors: Vec<(Option<Rect>, u32, u32, u32, u32)> = physical_rects
                    .iter()
                    .map(|&(sx, sy, sw, sh)| (None, sx, sy, sw, sh))
                    .collect();
                glass.draw_glass_pass_nested(
                    &self.gpu,
                    &mut encoder,
                    GlassPassTargets {
                        backdrop_view: &layers.backdrop_view,
                        target_view: &layers.composed_view,
                        viewport: draw_size,
                    },
                    &layers.composed_tex,
                    &self.overlay_glass_batches,
                    &glass_scissors,
                );
            }
        }

        // 3. Redraw only overlay vertices, scissored strictly to (damage_rect ∩ batch_clip).
        if !self.ov_scratch.verts.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("astra-partial-overlay-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &layers.composed_view,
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
                draw_size,
            );
        }

        // 4. Present cached composed texture to swapchain (single 6-vertex blit).
        let swap_size = (frame.texture.width(), frame.texture.height());
        self.blit_composed_to_swapchain(&mut encoder, &swap_view, swap_size);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (layer_size.0 as u64) * (layer_size.1 as u64);
        self.frames_presented += 1;
        self.stats.last_path = "overlay_partial";
        self.stats.backdrop_cache_hits += 1;
        self.stats.overlay_vertices = self.ov_scratch.verts.len();
        self.stats.damage_pixels = damage_px;
        self.stats.total_pixels = total_px;
    }
}

pub(super) struct OrderedPhaseData<'a> {
    pub geom_vbuf: &'a wgpu::Buffer,
    pub geom_ranges: &'a [(Option<Rect>, u32, u32)],
    pub img_batches: &'a [crate::ImageDrawBatch],
    pub img_draws: &'a [(usize, u64, u64, u32)],
    pub label: &'static str,
}

impl WgpuBackend {
    pub(super) fn record_ordered_ops(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        target_size: (u32, u32),
        order: &[crate::BatchOp],
        phase: OrderedPhaseData<'_>,
    ) {
        let mut cursor = 0usize;
        while cursor < order.len() {
            match order[cursor] {
                crate::BatchOp::Geometry(_) => {
                    let start = cursor;
                    while cursor < order.len()
                        && matches!(order[cursor], crate::BatchOp::Geometry(_))
                    {
                        cursor += 1;
                    }
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some(phase.label),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: target_view,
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
                    for op in &order[start..cursor] {
                        if let crate::BatchOp::Geometry(idx) = *op {
                            if let Some(&range) = phase.geom_ranges.get(idx) {
                                self.draw_ranges(
                                    &mut pass,
                                    phase.geom_vbuf,
                                    &[range],
                                    target_size,
                                );
                            }
                        }
                    }
                }
                crate::BatchOp::Image(_) => {
                    let start = cursor;
                    while cursor < order.len()
                        && matches!(order[cursor], crate::BatchOp::Image(_))
                    {
                        cursor += 1;
                    }
                    let mut slice_draws = Vec::new();
                    for op in &order[start..cursor] {
                        if let crate::BatchOp::Image(idx) = *op {
                            if let Some(d) =
                                phase.img_draws.iter().copied().find(|&(bi, ..)| bi == idx)
                            {
                                slice_draws.push(d);
                            }
                        }
                    }
                    if !slice_draws.is_empty() {
                        self.record_image_batches(
                            encoder,
                            target_view,
                            target_size,
                            phase.img_batches,
                            slice_draws,
                        );
                    }
                }
            }
        }
    }
}

impl WgpuBackend {
    pub(super) fn record_image_batches(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        target_size: (u32, u32),
        batches: &[crate::ImageDrawBatch],
        draws: Vec<(usize, u64, u64, u32)>,
    ) {
        let Some(image_pipeline) = self.image_pipeline.as_ref() else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-image-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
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
        pass.set_viewport(0.0, 0.0, target_size.0 as f32, target_size.1 as f32, 0.0, 1.0);
        for (batch_idx, tex_id, byte_offset, vert_count) in draws {
            if let Some(clip) = batches[batch_idx].clip {
                let Some((sx, sy, sw, sh)) = self.clamp_scissor_to(clip, target_size) else {
                    continue;
                };
                pass.set_scissor_rect(sx, sy, sw, sh);
            } else {
                pass.set_scissor_rect(0, 0, target_size.0, target_size.1);
            }
            image_pipeline.draw_uploaded_batch(&mut pass, tex_id, byte_offset, vert_count);
        }
    }

    fn blit_composed_to_swapchain(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        swap_view: &wgpu::TextureView,
        swap_size: (u32, u32),
    ) {
        let (Some(layers), Some(blit_pipeline)) =
            (self.layers.as_ref(), self.blit_pipeline.as_ref())
        else {
            return;
        };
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
        pass.set_pipeline(blit_pipeline);
        pass.set_bind_group(0, &layers.composed_bind_group, &[]);
        pass.set_scissor_rect(
            0,
            0,
            self.config.width.min(swap_size.0),
            self.config.height.min(swap_size.1),
        );
        pass.set_vertex_buffer(0, self.blit_vbuf.slice(..));
        pass.draw(0..6, 0..1);
    }
}
