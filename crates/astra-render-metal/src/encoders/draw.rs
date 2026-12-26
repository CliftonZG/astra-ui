//! Direct Metal tessellation and draw encoding for Astra [`DisplayList`] commands.

use crate::pipelines::quad::MetalQuadInstance;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

/// Appends 1 instanced descriptor for a rounded/solid quad in clip-space NDC.
pub fn push_metal_quad(
    out: &mut Vec<MetalQuadInstance>,
    rect: Rect,
    viewport: (f32, f32),
    color: ColorRgba,
    radius: f32,
) {
    push_metal_quad_styled(out, rect, viewport, color, radius, 0.0);
}

/// Appends 1 instanced descriptor for a filled (`border_width == 0.0`) or stroked SDF rounded quad.
pub fn push_metal_quad_styled(
    out: &mut Vec<MetalQuadInstance>,
    rect: Rect,
    viewport: (f32, f32),
    color: ColorRgba,
    radius: f32,
    border_width: f32,
) {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let cx = ((rect.x + rect.width * 0.5) / vw) * 2.0 - 1.0;
    let cy = 1.0 - ((rect.y + rect.height * 0.5) / vh) * 2.0;
    let ax = (rect.width * 0.5 / vw) * 2.0;
    let ay = -(rect.height * 0.5 / vh) * 2.0;

    out.push(MetalQuadInstance {
        center_ndc: [cx, cy],
        axis_x_ndc: [ax, 0.0],
        axis_y_ndc: [0.0, ay],
        uv_pad: [0.5, 0.5],
        color: [color.r, color.g, color.b, color.a],
        half_size: [rect.width * 0.5, rect.height * 0.5],
        radius,
        border_width,
    });
}

/// Appends 1 analytic Gaussian rounded-box drop-shadow quad (`border_width = -sigma`) with a soft Y-offset.
pub fn push_metal_quad_shadow(
    out: &mut Vec<MetalQuadInstance>,
    rect: Rect,
    viewport: (f32, f32),
    color: ColorRgba,
    radius: f32,
    blur: f32,
) {
    let sigma = (blur.max(1.0) * 0.45).max(0.5);
    let pad = sigma * 3.0;
    let offset_y = (blur * 0.25).clamp(0.0, 12.0);
    let shadow_rect = Rect::new(
        rect.x - pad,
        rect.y + offset_y - pad,
        rect.width + pad * 2.0,
        rect.height + pad * 2.0,
    );
    push_metal_quad_styled(out, shadow_rect, viewport, color, radius.max(0.0) + pad, -sigma);
}

/// Tessellates supported [`DrawCommand`] entries from `list` into [`MetalQuadInstance`] entries.
#[must_use]
pub fn tessellate_quads(list: &DisplayList, viewport: (f32, f32)) -> Vec<MetalQuadInstance> {
    let mut out = Vec::new();
    for cmd in &list.commands {
        match *cmd {
            DrawCommand::FillRect { rect, color } => {
                push_metal_quad(&mut out, rect, viewport, color, 0.0);
            }
            DrawCommand::RoundedRect {
                rect,
                radius,
                color,
            } => {
                push_metal_quad(&mut out, rect, viewport, color, radius);
            }
            DrawCommand::StrokeRect { rect, width, color } => {
                let w = width.max(0.5);
                push_metal_quad(
                    &mut out,
                    Rect::new(rect.x, rect.y, rect.width, w),
                    viewport,
                    color,
                    0.0,
                );
                push_metal_quad(
                    &mut out,
                    Rect::new(rect.x, rect.y + rect.height - w, rect.width, w),
                    viewport,
                    color,
                    0.0,
                );
                push_metal_quad(
                    &mut out,
                    Rect::new(rect.x, rect.y, w, rect.height),
                    viewport,
                    color,
                    0.0,
                );
                push_metal_quad(
                    &mut out,
                    Rect::new(rect.x + rect.width - w, rect.y, w, rect.height),
                    viewport,
                    color,
                    0.0,
                );
            }
            DrawCommand::Hairline {
                x0,
                y0,
                x1,
                y1,
                color,
            } => {
                let x = x0.min(x1);
                let y = y0.min(y1);
                let w = (x1 - x0).abs().max(1.0);
                let h = (y1 - y0).abs().max(1.0);
                push_metal_quad(&mut out, Rect::new(x, y, w, h), viewport, color, 0.0);
            }
            _ => {}
        }
    }
    out
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use crate::pipelines::quad::{native::QuadPipeline, MetalQuadInstance};
    use metal::{
        Buffer, CommandBuffer, CommandBufferRef, Device, MTLCommandBufferStatus, MTLPrimitiveType,
        MTLResourceOptions, RenderCommandEncoderRef,
    };

    const RING_SLOTS: usize = 3;
    const ALIGN: usize = 256;

    /// Triple-buffered shared Metal vertex ring eliminating per-frame `MTLBuffer` allocations,
    /// with per-slot GPU completion tracking so CPU uploads never race in-flight GPU reads.
    pub struct MetalBufferRing {
        slots: [Option<Buffer>; RING_SLOTS],
        capacities: [usize; RING_SLOTS],
        in_flight: [Option<CommandBuffer>; RING_SLOTS],
        frame: usize,
        offset: usize,
    }

    impl Default for MetalBufferRing {
        fn default() -> Self {
            Self::new()
        }
    }

    impl MetalBufferRing {
        /// Creates an empty lazy ring (no GPU allocation until first upload).
        #[must_use]
        pub fn new() -> Self {
            Self {
                slots: [None, None, None],
                capacities: [0; RING_SLOTS],
                in_flight: [None, None, None],
                frame: 0,
                offset: 0,
            }
        }

        /// Advances to the next ring slot and resets the write cursor to byte 0.
        ///
        /// If the oldest GPU command buffer targeting that slot (3 frames ago) has not yet
        /// completed, waits for it before reusing the shared buffer memory; in steady state
        /// `status() == Completed` takes the zero-wait fast path.
        pub fn begin_frame(&mut self) {
            self.frame = (self.frame + 1) % RING_SLOTS;
            self.offset = 0;
            if let Some(prev) = self.in_flight[self.frame].take() {
                if !matches!(
                    prev.status(),
                    MTLCommandBufferStatus::Completed | MTLCommandBufferStatus::Error
                ) {
                    prev.wait_until_completed();
                }
            }
        }

        /// Associates the committed `cmd` with the active ring slot so the slot will not be
        /// overwritten before the GPU finishes reading its vertices.
        pub fn track_command_buffer(&mut self, cmd: &CommandBufferRef) {
            self.in_flight[self.frame] = Some(cmd.to_owned());
        }

        /// Drops references to any tracked `MTLCommandBuffer`s that have already completed
        /// (or waits for all of them if `wait == true`) so Apple's Metal driver immediately
        /// releases their internal 8 MB tile/parameter heaps instead of pinning them while idle.
        pub fn release_completed(&mut self, wait: bool) {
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

        /// Copies `data` into the active ring slot and returns `(buffer, byte_offset)`.
        pub fn upload<T>(&mut self, device: &Device, data: &[T]) -> (&Buffer, u64) {
            let byte_len = std::mem::size_of_val(data);
            let aligned_offset = (self.offset + ALIGN - 1) & !(ALIGN - 1);
            let needed = aligned_offset + byte_len;

            if self.slots[self.frame].is_none() || self.capacities[self.frame] < needed {
                let new_cap = needed.max(64 * 1024).next_power_of_two();
                let buf = device.new_buffer(new_cap as u64, MTLResourceOptions::StorageModeShared);
                self.slots[self.frame] = Some(buf);
                self.capacities[self.frame] = new_cap;
                self.offset = byte_len;
                let buf_ref = self.slots[self.frame].as_ref().expect("slot buffer");
                unsafe {
                    let dst = buf_ref.contents().cast::<u8>();
                    std::ptr::copy_nonoverlapping(data.as_ptr().cast::<u8>(), dst, byte_len);
                }
                return (buf_ref, 0);
            }

            let buf_ref = self.slots[self.frame].as_ref().expect("slot buffer");
            unsafe {
                let dst = buf_ref.contents().cast::<u8>().add(aligned_offset);
                std::ptr::copy_nonoverlapping(data.as_ptr().cast::<u8>(), dst, byte_len);
            }
            self.offset = needed;
            (buf_ref, aligned_offset as u64)
        }
    }

    /// Uploads `instances` into a shared Metal buffer and encodes an instanced quad draw call.
    pub fn encode_quad_draw(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &QuadPipeline,
        instances: &[MetalQuadInstance],
    ) {
        if instances.is_empty() {
            return;
        }
        let byte_len = std::mem::size_of_val(instances) as u64;
        let ptr = instances.as_ptr().cast::<std::ffi::c_void>();
        let buffer =
            device.new_buffer_with_data(ptr, byte_len, MTLResourceOptions::StorageModeShared);
        encoder.set_render_pipeline_state(&pipeline.state);
        encoder.set_vertex_buffer(0, Some(&buffer), 0);
        encoder.draw_primitives_instanced(
            MTLPrimitiveType::TriangleStrip,
            0,
            4,
            instances.len() as u64,
        );
    }

    /// Uploads `instances` into `ring` and encodes an instanced quad draw call without allocating.
    pub fn encode_quad_draw_ring(
        device: &Device,
        encoder: &RenderCommandEncoderRef,
        pipeline: &QuadPipeline,
        ring: &mut MetalBufferRing,
        instances: &[MetalQuadInstance],
    ) {
        if instances.is_empty() {
            return;
        }
        let (buffer, offset) = ring.upload(device, instances);
        encoder.set_render_pipeline_state(&pipeline.state);
        encoder.set_vertex_buffer(0, Some(buffer), offset);
        encoder.draw_primitives_instanced(
            MTLPrimitiveType::TriangleStrip,
            0,
            4,
            instances.len() as u64,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tessellate_quads_emits_ndc_triangles_for_fill_and_rounded_rects() {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(0.0, 0.0, 100.0, 50.0),
            color: ColorRgba {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        });
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(100.0, 50.0, 100.0, 50.0),
            radius: 8.0,
            color: ColorRgba {
                r: 0.0,
                g: 0.5,
                b: 1.0,
                a: 1.0,
            },
        });

        let verts = tessellate_quads(&dl, (200.0, 100.0));
        assert_eq!(verts.len(), 2);
        assert!((verts[0].center_ndc[0] - (-0.5)).abs() < 1e-5);
        assert!((verts[0].center_ndc[1] - 0.5).abs() < 1e-5);
        assert!((verts[0].axis_x_ndc[0] - 0.5).abs() < 1e-5);
        assert!((verts[0].axis_y_ndc[1] - (-0.5)).abs() < 1e-5);
        assert!((verts[1].radius - 8.0).abs() < 1e-5);

        let mut stroke_dl = DisplayList::new();
        stroke_dl.push(DrawCommand::StrokeRect {
            rect: Rect::new(10.0, 10.0, 80.0, 40.0),
            width: 2.0,
            color: ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        });
        assert_eq!(tessellate_quads(&stroke_dl, (200.0, 100.0)).len(), 4);

        let mut hairline_dl = DisplayList::new();
        hairline_dl.push(DrawCommand::Hairline {
            x0: 0.0,
            y0: 24.0,
            x1: 200.0,
            y1: 24.0,
            color: ColorRgba {
                r: 0.5,
                g: 0.5,
                b: 0.5,
                a: 1.0,
            },
        });
        assert_eq!(tessellate_quads(&hairline_dl, (200.0, 100.0)).len(), 1);
    }
}
