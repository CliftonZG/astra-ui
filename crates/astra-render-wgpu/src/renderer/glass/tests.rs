use super::*;
use crate::GpuContext;
use wgpu::util::DeviceExt;

#[test]
fn glass_softens_text_scale_stripes_without_rebuilding_per_surface() {
    let instance = wgpu::Instance::default();
    let Some(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
        eprintln!("Skipping glass readback: no GPU adapter");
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
    let device = gpu.device();
    let queue = gpu.queue();
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let size = wgpu::Extent3d {
        width: 256,
        height: 128,
        depth_or_array_layers: 1,
    };
    let desc = wgpu::TextureDescriptor {
        label: None,
        size,
        format,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    };
    let stripes: Vec<u8> = (0..256 * 128)
        .flat_map(|i| {
            let c = if i % 16 < 8 { 255 } else { 0 };
            [c, c, c, 255]
        })
        .collect();
    let src = device.create_texture_with_data(queue, &desc, Default::default(), &stripes);
    let backdrop_view = &src.create_view(&Default::default());
    let target = device.create_texture(&desc);
    let target_view = &target.create_view(&Default::default());
    let mut pipeline = GlassPipeline::new(device, format, 256, 128);
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut vertices = Vec::new();
    for (x, blur) in [(0.0, 0.0), (128.0, 36.0)] {
        pipeline.rebuild_blur_if_needed(device, queue, &mut encoder, backdrop_view, 256, 128);
        push_glass_quad(
            &mut vertices,
            Rect::new(x, 0.0, 128.0, 128.0),
            [256.0, 128.0],
            [0.0; 4],
            [18.0, 8.0, 0.6, 0.6],
            [12.0, 1.0, 1.0, blur],
        );
    }
    assert_eq!(pipeline.blur_rebuilds, 1);
    pipeline.draw_glass_pass(
        &gpu,
        &mut encoder,
        GlassPassTargets {
            backdrop_view,
            target_view,
            viewport: (256, 128),
        },
        &[GlassBatch {
            clip: None,
            vertices,
        }],
        &[(None, 0, 0, 256, 128)],
    );
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 1024,
        mapped_at_creation: false,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d { x: 0, y: 64, z: 0 },
            ..target.as_image_copy()
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(1024),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d { height: 1, ..size },
    );
    queue.submit([encoder.finish()]);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::Maintain::Wait);
    let data = buffer.slice(..).get_mapped_range();
    assert!(data[64 * 4] > 245 && data[72 * 4] < 32);
    for x in 160..224 {
        assert!((170..205).contains(&data[x * 4]), "x={x}: {}", data[x * 4]);
    }
}
