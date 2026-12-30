use super::*;

impl WgpuBackend {
    /// Partial-damage offscreen path while Liquid Glass is open: sub-rect DMA restore from
    /// `backdrop_tex` -> `composed_tex`, zero blur rebuilds, and scissored overlay draw.
    pub(in crate::renderer::backend) fn present_layers_partial(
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
        let swap_view = self.swap_view(&frame);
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
        self.finish_present(frame);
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
