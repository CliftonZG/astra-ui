//! Optional GPU pixel readback returning the shared [`RgbaCanvas`] so the GPU path reuses the
//! same compare/export API (`diff`, `pixel_hash`, `to_ppm`, `to_png`) as the software renderer.
//!
//! This never makes the default gate require a GPU: adapter acquisition is the caller's job, so
//! the readback test mirrors `renderer/glass/tests.rs` and self-skips when
//! `request_adapter` returns `None`. See that test for the canonical skip pattern.

use crate::GpuContext;
use astra_render_software::RgbaCanvas;

/// Renders into an `Rgba8UnormSrgb` target of `width x height` via `draw`, then copies it back
/// into a tight (un-padded) [`RgbaCanvas`].
///
/// `draw` receives the command encoder and the target texture view; it should record a render
/// pass that writes the target (e.g. a clear or a `GlassPipeline` pass). The result is a
/// straight-alpha RGBA8 canvas identical in layout to a software [`capture`], so golden diffing
/// and hashing behave the same on GPU output.
///
/// wgpu requires each copied row to be 256-byte aligned (`bytes_per_row`); this wrapper copies the
/// padded rows out, then strips the padding so `RgbaCanvas.pixels` is exactly `width * height * 4`
/// bytes. Panics only on genuine "cannot continue" GPU invariants (buffer mapping failure), which
/// surface as actionable messages.
///
/// [`capture`]: astra_render_software::capture
#[must_use]
pub fn readback_rgba(
    gpu: &GpuContext,
    width: u32,
    height: u32,
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView),
) -> RgbaCanvas {
    let (width, height) = (width.max(1), height.max(1));
    let device = gpu.device();
    let queue = gpu.queue();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("astra-readback-target"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());

    let mut encoder = device.create_command_encoder(&Default::default());
    draw(&mut encoder, &target_view);
    queue.submit([encoder.finish()]);
    copy_rgba(gpu, &target)
        .expect("render target readback failed; check the GPU device and requested dimensions")
}

pub(crate) fn copy_rgba(gpu: &GpuContext, target: &wgpu::Texture) -> Result<RgbaCanvas, String> {
    let device = gpu.device();
    let queue = gpu.queue();
    let size = target.size();
    let (width, height) = (size.width, size.height);
    let bgra = match target.format() {
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
        format => return Err(format!("unsupported screenshot surface format: {format:?}")),
    };
    if !target.usage().contains(wgpu::TextureUsages::COPY_SRC) {
        return Err("this GPU surface does not support pixel readback".into());
    }

    // wgpu mandates 256-byte-aligned `bytes_per_row` for texture->buffer copies.
    let unpadded = (width * 4) as usize;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
    let padded = unpadded.div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("astra-readback-buffer"),
        size: (padded * height as usize) as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded as u32),
                rows_per_image: Some(height),
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);

    let (sender, receiver) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device.poll(wgpu::Maintain::Wait);
    receiver
        .try_recv()
        .map_err(|err| format!("readback did not complete: {err}"))?
        .map_err(|err| format!("could not map screenshot pixels: {err}"))?;

    let mut canvas = RgbaCanvas::new(width, height, [0, 0, 0, 0]);
    {
        let data = buffer.slice(..).get_mapped_range();
        for row in 0..height as usize {
            let src = row * padded;
            let dst = row * unpadded;
            canvas.pixels[dst..dst + unpadded].copy_from_slice(&data[src..src + unpadded]);
        }
    }
    buffer.unmap();
    if bgra {
        for pixel in canvas.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    Ok(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readback_of_solid_clear_matches_fill_or_skips_without_adapter() {
        let instance = wgpu::Instance::default();
        let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default()))
        else {
            eprintln!("Skipping GPU readback: no GPU adapter");
            return;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default(), None)).unwrap();
        let gpu = GpuContext {
            instance,
            adapter,
            device,
            queue,
        };

        // Clear the target to a known color; the read-back canvas must match that fill.
        let clear = wgpu::Color {
            r: 0.2,
            g: 0.4,
            b: 0.9,
            a: 1.0,
        };
        let canvas = readback_rgba(&gpu, 300, 17, |encoder, view| {
            encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("astra-readback-clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clear),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                })
                .forget_lifetime();
        });
        // Exact linear-to-sRGB: 0.2 -> 124, 0.4 -> 170, 0.9 -> 243. Allow +/-3 for GPU rounding.
        let expected = [124u8, 170, 243, 255];
        let golden = RgbaCanvas::new(300, 17, expected);
        let diff = canvas.diff(&golden, 3);
        assert!(diff.is_match(), "{}", diff.summary());
    }
}
