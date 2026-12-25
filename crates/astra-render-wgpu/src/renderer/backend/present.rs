//! Frame submission, partial-damage overlay compositing, and atlas upload for [`WgpuBackend`].

use super::WgpuBackend;
use crate::glass::GlassPassTargets;
use crate::tessellator::{DrawBatch, Vertex};
use astra_render::Rect;

type ClipRange = (Option<Rect>, u32, u32);

impl WgpuBackend {
    /// Full frame path: rebuilds `backdrop_tex`, copies to `composed_tex`, renders overlay, presents.
    pub fn present_full_backdrop(&mut self) {
        self.upload_atlas_if_dirty();
        let (bd_verts, bd_ranges) = flatten_batches(&self.backdrop_batches);
        let (pre_verts, pre_ranges) = flatten_batches(&self.overlay_pre_batches);
        let (ov_verts, ov_ranges) = flatten_batches(&self.overlay_batches);
        self.backdrop_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &bd_verts);
        self.overlay_pre_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &pre_verts);
        self.overlay_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &ov_verts);
        self.last_quad_count = (bd_verts.len() + pre_verts.len() + ov_verts.len()) / 6;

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
            self.draw_ranges(&mut pass, self.backdrop_vbuf.buffer(), &bd_ranges);
        }

        // 2. Copy retained backdrop -> composed layer & mark cached glass blur pyramid dirty.
        self.glass.mark_blur_dirty();
        encoder.copy_texture_to_texture(
            self.layers.backdrop_tex.as_image_copy(),
            self.layers.composed_tex.as_image_copy(),
            wgpu::Extent3d {
                width: self.layers.width,
                height: self.layers.height,
                depth_or_array_layers: 1,
            },
        );

        // 3. Draw pre-glass overlay UI (e.g., soft shadows underneath glass cards).
        if !pre_verts.is_empty() {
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
            self.draw_ranges(&mut pass, self.overlay_pre_vbuf.buffer(), &pre_ranges);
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
        if !ov_verts.is_empty() {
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
            self.draw_ranges(&mut pass, self.overlay_vbuf.buffer(), &ov_ranges);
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
        self.blit_composed_to_swapchain(&mut encoder, &swap_view);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        // Non-blocking reclaim of completed Metal staging buffers / command pools.
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "full_backdrop";
        self.stats.full_backdrop_renders += 1;
        self.stats.overlay_vertices = ov_verts.len();
        self.stats.damage_pixels = total_px;
        self.stats.total_pixels = total_px;
    }

    /// Partial-damage fast path (e.g., blinking caret): zero backdrop work, sub-rect DMA restore,
    /// and hardware scissored overlay draw directly into the cached `composed_tex`.
    pub fn present_overlay_partial(&mut self, damage_rects: &[Rect]) {
        let mut damage_px: u64 = 0;
        let physical_rects: Vec<(u32, u32, u32, u32)> = damage_rects
            .iter()
            .filter_map(|r| self.clamp_scissor(*r))
            .collect();
        if physical_rects.is_empty() {
            return;
        }

        self.upload_atlas_if_dirty();
        let (pre_verts, pre_ranges) = flatten_batches(&self.overlay_pre_batches);
        let (ov_verts, ov_ranges) = flatten_batches(&self.overlay_batches);
        self.overlay_pre_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &pre_verts);
        self.overlay_vbuf
            .upload(&self.gpu.device, &self.gpu.queue, &ov_verts);
        self.last_quad_count = (pre_verts.len() + ov_verts.len()) / 6;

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
        if !pre_verts.is_empty() {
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
                &pre_ranges,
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
        if !ov_verts.is_empty() {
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
                &ov_ranges,
                damage_rects,
            );
        }

        // 4. Present cached composed texture to swapchain (single 6-vertex blit).
        self.blit_composed_to_swapchain(&mut encoder, &swap_view);
        self.gpu.queue.submit(std::iter::once(encoder.finish()));
        frame.present();
        // Non-blocking reclaim of completed Metal staging buffers / command pools.
        self.gpu.device.poll(wgpu::Maintain::Poll);

        let total_px = (self.layers.width as u64) * (self.layers.height as u64);
        self.frames_presented += 1;
        self.stats.last_path = "overlay_partial";
        self.stats.backdrop_cache_hits += 1;
        self.stats.overlay_vertices = ov_verts.len();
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
        pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
        pass.set_vertex_buffer(0, self.blit_vbuf.slice(..));
        pass.draw(0..6, 0..1);
    }

    fn upload_atlas_if_dirty(&mut self) {
        if !self.text_engine.atlas().is_dirty() {
            return;
        }
        let atlas = self.text_engine.atlas();
        self.gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            atlas.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.width()),
                rows_per_image: Some(atlas.height()),
            },
            wgpu::Extent3d {
                width: atlas.width(),
                height: atlas.height(),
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

fn flatten_batches(batches: &[DrawBatch]) -> (Vec<Vertex>, Vec<ClipRange>) {
    let mut verts = Vec::new();
    let mut ranges = Vec::with_capacity(batches.len());
    for batch in batches {
        let start = verts.len() as u32;
        let count = batch.vertices.len() as u32;
        verts.extend_from_slice(&batch.vertices);
        ranges.push((batch.clip, start, count));
    }
    (verts, ranges)
}
