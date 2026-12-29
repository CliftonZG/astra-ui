//! Multi-bounce nested Liquid Glass layer splitting and compositing helpers.
//!
//! When glass quads do not overlap, everything stays in layer 0 with zero extra GPU passes.
//! When an inner glass capsule overlaps an outer glass bar, it is promoted to the next layer
//! so it copies, blurs, and refracts the already-rendered outer glass and its specular rim.

use super::{GlassBatch, GlassPassTargets, GlassPipeline, GlassVertex};

/// Upper bound on nested glass passes per frame to keep GPU cost strictly bounded.
pub(super) const MAX_NESTED_GLASS_LAYERS: usize = 4;

type Bounds = [f32; 4]; // [min_x, min_y, max_x, max_y]

fn quad_bounds(quad: &[GlassVertex]) -> Bounds {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for v in quad {
        min_x = min_x.min(v.pos[0]);
        min_y = min_y.min(v.pos[1]);
        max_x = max_x.max(v.pos[0]);
        max_y = max_y.max(v.pos[1]);
    }
    [min_x, min_y, max_x, max_y]
}

fn bounds_overlap(a: Bounds, b: Bounds) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// Splits painter-ordered glass quads into the minimal number of non-overlapping layers.
pub(super) fn split_glass_layers(
    batches: &[GlassBatch],
    u_scale: f32,
    v_scale: f32,
) -> Vec<Vec<GlassVertex>> {
    let mut layer_bounds: Vec<Vec<Bounds>> = Vec::new();
    let mut layer_verts: Vec<Vec<GlassVertex>> = Vec::new();

    for batch in batches {
        for quad in batch.vertices.as_chunks::<6>().0 {
            let b = quad_bounds(quad);
            let mut target = 0usize;
            for (idx, existing) in layer_bounds.iter().enumerate() {
                if existing.iter().any(|&eb| bounds_overlap(eb, b)) {
                    target = (idx + 1).min(MAX_NESTED_GLASS_LAYERS - 1);
                }
            }
            while layer_bounds.len() <= target {
                layer_bounds.push(Vec::new());
                layer_verts.push(Vec::new());
            }
            layer_bounds[target].push(b);
            for &v in quad {
                layer_verts[target].push(GlassVertex {
                    screen_uv: [v.screen_uv[0] * u_scale, v.screen_uv[1] * v_scale],
                    ..v
                });
            }
        }
    }

    layer_verts.retain(|v| !v.is_empty());
    layer_verts
}

impl GlassPipeline {
    fn ensure_nested_target(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) {
        let needs_alloc = self
            .nested_tex
            .as_ref()
            .is_none_or(|t| t.width() != width || t.height() != height || t.format() != self.format);
        if needs_alloc {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("astra-nested-glass-backdrop"),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.nested_tex = Some(tex);
            self.nested_view = Some(view);
        }
    }

    fn make_glass_bind_group(
        &self,
        device: &wgpu::Device,
        backdrop_view: &wgpu::TextureView,
        pyramid: &[wgpu::TextureView; 4],
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("astra-glass-bg"),
            layout: &self.glass_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&pyramid[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&pyramid[0]),
                },
            ],
        })
    }

    fn draw_vertex_range(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        viewport: (u32, u32),
        bg: &wgpu::BindGroup,
        vert_range: std::ops::Range<u32>,
        scissors: &[(Option<astra_render::Rect>, u32, u32, u32, u32)],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("astra-glass-pass"),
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
        pass.set_viewport(0.0, 0.0, viewport.0.max(1) as f32, viewport.1.max(1) as f32, 0.0, 1.0);
        pass.set_pipeline(&self.glass_pipeline);
        pass.set_bind_group(0, bg, &[]);
        pass.set_vertex_buffer(0, self.glass_vbuf.slice(..));
        for &(_, sx, sy, sw, sh) in scissors {
            if sw > 0 && sh > 0 {
                pass.set_scissor_rect(sx, sy, sw, sh);
                pass.draw(vert_range.clone(), 0..1);
            }
        }
    }

    /// Draws glass quads with automatic multi-bounce nested refraction when quads overlap.
    pub fn draw_glass_pass_nested(
        &mut self,
        gpu: &crate::GpuContext,
        encoder: &mut wgpu::CommandEncoder,
        targets: GlassPassTargets<'_>,
        target_tex: &wgpu::Texture,
        batches: &[GlassBatch],
        scissors: &[(Option<astra_render::Rect>, u32, u32, u32, u32)],
    ) {
        if scissors.is_empty() {
            return;
        }
        let u_scale = (targets.viewport.0 as f32 / self.size.0.max(1) as f32).clamp(0.0, 1.0);
        let v_scale = (targets.viewport.1 as f32 / self.size.1.max(1) as f32).clamp(0.0, 1.0);
        let layers = split_glass_layers(batches, u_scale, v_scale);
        if layers.is_empty() {
            return;
        }

        // Upload every layer once into non-overlapping slices of `self.glass_vbuf`.
        let mut combined = Vec::new();
        let mut ranges = Vec::with_capacity(layers.len());
        for layer in &layers {
            let start = combined.len() as u32;
            combined.extend_from_slice(layer);
            ranges.push(start..combined.len() as u32);
        }
        let bytes = bytemuck::cast_slice(&combined);
        let needed = bytes.len() as u64;
        if needed > self.glass_vbuf_cap {
            let cap = needed.next_power_of_two().max(self.glass_vbuf_cap * 2);
            self.glass_vbuf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("astra-glass-vbuf"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.glass_vbuf_cap = cap;
        }
        gpu.queue.write_buffer(&self.glass_vbuf, 0, bytes);

        // Layer 0 samples the clean backdrop and its already-built Kawase blur pyramid.
        let Some(pyramid) = self.pyramid.as_ref() else {
            return;
        };
        let bg0 = self.make_glass_bind_group(&gpu.device, targets.backdrop_view, pyramid);
        self.draw_vertex_range(
            encoder,
            targets.target_view,
            targets.viewport,
            &bg0,
            ranges[0].clone(),
            scissors,
        );

        if layers.len() == 1 {
            return;
        }

        // Layers 1..N capture `composed_tex` (including outer glass & bevel rim), blur it,
        // and draw the inner capsules sampling the nested glass snapshot.
        let (layer_w, layer_h) = self.size;
        self.ensure_nested_target(&gpu.device, layer_w, layer_h);
        for range in ranges.into_iter().skip(1) {
            let Some(nested_tex) = self.nested_tex.as_ref() else {
                break;
            };
            encoder.copy_texture_to_texture(
                target_tex.as_image_copy(),
                nested_tex.as_image_copy(),
                wgpu::Extent3d {
                    width: targets.viewport.0.min(nested_tex.width()),
                    height: targets.viewport.1.min(nested_tex.height()),
                    depth_or_array_layers: 1,
                },
            );
            self.blur_dirty = true;
            if let Some(nested_view) = self.nested_view.take() {
                self.rebuild_blur_if_needed(
                    &gpu.device,
                    &gpu.queue,
                    encoder,
                    &nested_view,
                    layer_w,
                    layer_h,
                );
                if let Some(pyr) = self.pyramid.as_ref() {
                    let bgi = self.make_glass_bind_group(&gpu.device, &nested_view, pyr);
                    self.draw_vertex_range(
                        encoder,
                        targets.target_view,
                        targets.viewport,
                        &bgi,
                        range,
                        scissors,
                    );
                }
                self.nested_view = Some(nested_view);
            }
        }
        // Mark dirty so a subsequent partial pass rebuilds clean backdrop blur instead of
        // reusing the nested snapshot pyramid.
        self.blur_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::push_glass_quad;
    use astra_render::Rect;

    fn make_batch(rect: Rect) -> GlassBatch {
        let mut vertices = Vec::new();
        push_glass_quad(
            &mut vertices,
            rect,
            [1000.0, 600.0],
            [1.0, 1.0, 1.0, 0.3],
            [12.0, 12.0, 1.0, 1.0],
            [16.0, 1.2, 1.0, 16.0],
        );
        GlassBatch {
            clip: None,
            vertices,
        }
    }

    #[test]
    fn non_overlapping_quads_stay_in_single_layer() {
        let batches = vec![
            make_batch(Rect::new(20.0, 20.0, 200.0, 60.0)),
            make_batch(Rect::new(300.0, 20.0, 200.0, 60.0)),
        ];
        let layers = split_glass_layers(&batches, 1.0, 1.0);
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].len(), 12);
    }

    #[test]
    fn overlapping_capsule_promotes_to_nested_layer_and_caps() {
        let batches = vec![
            make_batch(Rect::new(100.0, 100.0, 400.0, 50.0)),
            make_batch(Rect::new(110.0, 106.0, 80.0, 38.0)),
        ];
        let layers = split_glass_layers(&batches, 0.5, 0.5);
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].len(), 6);
        assert_eq!(layers[1].len(), 6);

        let stack: Vec<GlassBatch> = (0..6)
            .map(|_| make_batch(Rect::new(10.0, 10.0, 100.0, 100.0)))
            .collect();
        let capped = split_glass_layers(&stack, 1.0, 1.0);
        assert_eq!(capped.len(), MAX_NESTED_GLASS_LAYERS);
    }
}
