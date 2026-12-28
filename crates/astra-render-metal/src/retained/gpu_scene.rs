//! Persistent GPU-side backdrop instance buffer eliminating per-frame CPU ring re-uploads.
//!
//! Unchanged backdrop nodes stay resident in a single `StorageModeShared` `MTLBuffer` across
//! frames. When `MetalNodeCache::generation()` advances, the scene re-packs batches into a
//! reusable buffer (lazily ping-ponging to a second slot if the GPU is still reading the active
//! buffer, so CPU updates never block or race in-flight frames).

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub(crate) mod native {
    use super::super::node_cache::MetalNodeCache;
    use crate::encoders::frame::OrderedDrawBatch;
    use crate::pipelines::gradient::native::GradientPipeline;
    use crate::pipelines::image::native::ImagePipeline;
    use crate::pipelines::quad::native::QuadPipeline;
    use crate::pipelines::ripple::native::RipplePipeline;
    use crate::pipelines::text::native::TextPipeline;
    use crate::scissor::{apply_scissor, ScissorBounds};
    use metal::{
        Buffer, CommandBuffer, CommandBufferRef, Device, MTLCommandBufferStatus, MTLPrimitiveType,
        MTLResourceOptions, RenderCommandEncoderRef, Texture,
    };
    use std::collections::HashMap;

    const ALIGN: usize = 256;
    const MIN_CAP: usize = 64 * 1024;
    const SLOTS: usize = 2;

    #[derive(Debug, Clone, Copy)]
    enum BatchKind {
        Quads,
        Gradients,
        Image { texture_id: u64 },
        Text,
        Ripples,
    }

    #[derive(Debug, Clone, Copy)]
    struct GpuBatchSlice {
        kind: BatchKind,
        scissor: ScissorBounds,
        offset: u64,
        count: u64,
    }

    /// Persistent GPU buffer holding packed backdrop instances across frames.
    pub(crate) struct GpuBackdropScene {
        buffers: [Option<Buffer>; SLOTS],
        capacities: [usize; SLOTS],
        in_flight: [Option<CommandBuffer>; SLOTS],
        active: usize,
        slices: Vec<GpuBatchSlice>,
        uploaded_generation: Option<u64>,
        pub uploads: u64,
        pub replays: u64,
    }

    impl Default for GpuBackdropScene {
        fn default() -> Self {
            Self::new()
        }
    }

    impl GpuBackdropScene {
        pub(crate) fn new() -> Self {
            Self {
                buffers: [None, None],
                capacities: [0; SLOTS],
                in_flight: [None, None],
                active: 0,
                slices: Vec::new(),
                uploaded_generation: None,
                uploads: 0,
                replays: 0,
            }
        }

        /// Re-packs `cache` into a persistent GPU buffer only if its generation changed.
        /// Returns `true` when an upload occurred, `false` on a zero-copy clean replay.
        pub(crate) fn sync_if_dirty(&mut self, device: &Device, cache: &MetalNodeCache) -> bool {
            let gen = cache.generation();
            if self.uploaded_generation == Some(gen) {
                return false;
            }
            let total_bytes = measure_packed_bytes(cache);
            self.slices.clear();
            if total_bytes == 0 {
                self.uploaded_generation = Some(gen);
                self.uploads += 1;
                return true;
            }

            // Pick a slot not currently referenced by an in-flight command buffer (lazy ping-pong).
            if self.is_slot_busy(self.active) {
                let alt = 1 - self.active;
                if self.is_slot_busy(alt) {
                    if let Some(cmd) = self.in_flight[alt].take() {
                        cmd.wait_until_completed();
                    }
                }
                self.active = alt;
            }

            let slot = self.active;
            if self.buffers[slot].is_none() || self.capacities[slot] < total_bytes {
                let cap = total_bytes.max(MIN_CAP).next_power_of_two();
                let buf = device.new_buffer(cap as u64, MTLResourceOptions::StorageModeShared);
                self.buffers[slot] = Some(buf);
                self.capacities[slot] = cap;
            }

            let buf = self.buffers[slot].as_ref().expect("scene slot buffer");
            let mut cursor = 0usize;
            for batch in cache.iter_batches() {
                if let Some((kind, scissor, bytes, count)) = batch_view(batch) {
                    if count == 0 {
                        continue;
                    }
                    let aligned = (cursor + ALIGN - 1) & !(ALIGN - 1);
                    unsafe {
                        let dst = buf.contents().cast::<u8>().add(aligned);
                        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
                    }
                    self.slices.push(GpuBatchSlice {
                        kind,
                        scissor,
                        offset: aligned as u64,
                        count,
                    });
                    cursor = aligned + bytes.len();
                }
            }
            self.uploaded_generation = Some(gen);
            self.uploads += 1;
            true
        }

        /// Replays all packed backdrop batches straight from the persistent GPU buffer with
        /// zero CPU vertex copies.
        #[allow(clippy::too_many_arguments)]
        pub(crate) fn encode_all(
            &mut self,
            encoder: &RenderCommandEncoderRef,
            quads: &QuadPipeline,
            gradients: &GradientPipeline,
            images: Option<&ImagePipeline>,
            text_pipe: &TextPipeline,
            ripples: &RipplePipeline,
            atlas_tex: &Texture,
            textures: &HashMap<u64, Texture>,
            target_size: (u32, u32),
            scissor_div: u64,
        ) {
            let Some(buffer) = self.buffers[self.active].as_ref() else {
                return;
            };
            let div = scissor_div.max(1);
            for slice in &self.slices {
                let Some(sc) = clamp_scissor(slice.scissor, target_size, div) else {
                    continue;
                };
                match slice.kind {
                    BatchKind::Quads => {
                        apply_scissor(encoder, sc);
                        encoder.set_render_pipeline_state(&quads.state);
                        encoder.set_vertex_buffer(0, Some(buffer), slice.offset);
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            slice.count,
                        );
                    }
                    BatchKind::Gradients => {
                        apply_scissor(encoder, sc);
                        encoder.set_render_pipeline_state(&gradients.state);
                        encoder.set_vertex_buffer(0, Some(buffer), slice.offset);
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            slice.count,
                        );
                    }
                    BatchKind::Image { texture_id } => {
                        if let (Some(img_pipe), Some(tex)) = (images, textures.get(&texture_id)) {
                            apply_scissor(encoder, sc);
                            encoder.set_render_pipeline_state(&img_pipe.state);
                            encoder.set_vertex_buffer(0, Some(buffer), slice.offset);
                            encoder.set_fragment_texture(0, Some(tex));
                            encoder.set_fragment_sampler_state(0, Some(&img_pipe.sampler));
                            encoder.draw_primitives_instanced(
                                MTLPrimitiveType::TriangleStrip,
                                0,
                                4,
                                slice.count,
                            );
                        }
                    }
                    BatchKind::Text => {
                        apply_scissor(encoder, sc);
                        encoder.set_render_pipeline_state(&text_pipe.state);
                        encoder.set_vertex_buffer(0, Some(buffer), slice.offset);
                        encoder.set_fragment_texture(0, Some(atlas_tex));
                        encoder.set_fragment_sampler_state(0, Some(&text_pipe.sampler));
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            slice.count,
                        );
                    }
                    BatchKind::Ripples => {
                        apply_scissor(encoder, sc);
                        encoder.set_render_pipeline_state(&ripples.state);
                        encoder.set_vertex_buffer(0, Some(buffer), slice.offset);
                        encoder.draw_primitives_instanced(
                            MTLPrimitiveType::TriangleStrip,
                            0,
                            4,
                            slice.count,
                        );
                    }
                }
            }
            self.replays += 1;
        }

        pub(crate) fn track_command_buffer(&mut self, cmd: &CommandBufferRef) {
            if self.buffers[self.active].is_some() {
                self.in_flight[self.active] = Some(cmd.to_owned());
            }
        }

        pub(crate) fn release_completed(&mut self, wait: bool) {
            for slot in &mut self.in_flight {
                let Some(cmd) = slot.as_ref() else {
                    continue;
                };
                if wait {
                    if !matches!(
                        cmd.status(),
                        MTLCommandBufferStatus::Completed | MTLCommandBufferStatus::Error
                    ) {
                        cmd.wait_until_completed();
                    }
                    *slot = None;
                } else if matches!(
                    cmd.status(),
                    MTLCommandBufferStatus::Completed | MTLCommandBufferStatus::Error
                ) {
                    *slot = None;
                }
            }
        }

        fn is_slot_busy(&mut self, slot: usize) -> bool {
            let Some(cmd) = self.in_flight[slot].as_ref() else {
                return false;
            };
            if matches!(
                cmd.status(),
                MTLCommandBufferStatus::Completed | MTLCommandBufferStatus::Error
            ) {
                self.in_flight[slot] = None;
                false
            } else {
                true
            }
        }
    }

    fn as_bytes<T>(slice: &[T]) -> &[u8] {
        unsafe { std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), std::mem::size_of_val(slice)) }
    }

    fn batch_view(batch: &OrderedDrawBatch) -> Option<(BatchKind, ScissorBounds, &[u8], u64)> {
        match batch {
            OrderedDrawBatch::Quads { scissor, vertices } => {
                Some((BatchKind::Quads, *scissor, as_bytes(vertices), vertices.len() as u64))
            }
            OrderedDrawBatch::Gradients { scissor, vertices } => Some((
                BatchKind::Gradients,
                *scissor,
                as_bytes(vertices),
                vertices.len() as u64,
            )),
            OrderedDrawBatch::Image {
                scissor,
                texture_id,
                vertices,
            } => Some((
                BatchKind::Image {
                    texture_id: *texture_id,
                },
                *scissor,
                as_bytes(vertices),
                vertices.len() as u64,
            )),
            OrderedDrawBatch::Text { scissor, vertices } => {
                Some((BatchKind::Text, *scissor, as_bytes(vertices), vertices.len() as u64))
            }
            OrderedDrawBatch::Ripples { scissor, vertices } => {
                Some((BatchKind::Ripples, *scissor, as_bytes(vertices), vertices.len() as u64))
            }
            OrderedDrawBatch::Glass { .. } | OrderedDrawBatch::Video { .. } => None,
        }
    }

    fn measure_packed_bytes(cache: &MetalNodeCache) -> usize {
        let mut cursor = 0usize;
        for batch in cache.iter_batches() {
            if let Some((_, _, bytes, count)) = batch_view(batch) {
                if count > 0 {
                    let aligned = (cursor + ALIGN - 1) & !(ALIGN - 1);
                    cursor = aligned + bytes.len();
                }
            }
        }
        cursor
    }

    fn clamp_scissor(s: ScissorBounds, target_size: (u32, u32), div: u64) -> Option<ScissorBounds> {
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
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::retained::node_cache::MetalNodeCtx;
        use astra_render::{ColorRgba, DisplayList, DrawCommand, EffectQuality, Rect};
        use astra_text::{FontStyle, TextEngine};

        #[test]
        fn clean_backdrop_replays_skip_cpu_reupload() {
            let Some(device) = Device::system_default() else {
                return;
            };
            let mut cache = MetalNodeCache::new();
            let mut engine = TextEngine::new();
            let mut scene = GpuBackdropScene::new();

            let mut dl = DisplayList::new();
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(0.0, 0.0, 120.0, 40.0),
                color: ColorRgba {
                    r: 0.2,
                    g: 0.4,
                    b: 0.8,
                    a: 1.0,
                },
            });
            let ctx = MetalNodeCtx {
                logical_w: 200.0,
                logical_h: 100.0,
                scale_factor: 2.0,
                drawable_size: (400, 200),
                style: FontStyle::Sans,
                effect_quality: EffectQuality::Ultra,
            };
            cache.update_node(1, &dl, ctx, &mut engine);

            assert!(scene.sync_if_dirty(&device, &cache), "initial sync uploads");
            assert_eq!(scene.uploads, 1);
            assert!(!scene.sync_if_dirty(&device, &cache), "unchanged frame skips upload");
            assert_eq!(scene.uploads, 1);

            cache.update_node(1, &dl, ctx, &mut engine);
            assert!(scene.sync_if_dirty(&device, &cache), "mutated node re-uploads");
            assert_eq!(scene.uploads, 2);

            cache.remove_node(1);
            assert!(scene.sync_if_dirty(&device, &cache), "removed node re-syncs");
            assert_eq!(scene.uploads, 3);
        }
    }
}
