//! Minimal direct-Metal startup, pipeline compile, and `phys_footprint` benchmark.
//!
//! Run with:
//! `cargo run --release -p astra-render-metal --example metal_bench`

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn main() {
    use astra_render_metal::{MetalBackend, MetalSurface, QuadPipeline, TextPipeline};
    use metal::MTLPixelFormat;
    use std::time::Instant;

    let t0 = Instant::now();
    let backend = MetalBackend::new_headless().expect("init Metal device");
    let t_dev = t0.elapsed().as_secs_f64() * 1000.0;

    let _quad = QuadPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)
        .expect("compile quad pipeline");
    let _text = TextPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)
        .expect("compile text pipeline");
    let _atlas = TextPipeline::create_atlas_texture(backend.device(), 1024, 1024);
    let _surface = MetalSurface::new(backend.device(), 1240, 840, MTLPixelFormat::BGRA8Unorm_sRGB);
    let t_total = t0.elapsed().as_secs_f64() * 1000.0;

    println!(
        "metal_bench device='{}' dev_init={t_dev:.2}ms full_init={t_total:.2}ms",
        backend.device_name()
    );
    // Keep process alive briefly if caller passes `--hold` for `footprint -p`.
    if std::env::args().any(|a| a == "--hold") {
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn main() {
    println!("metal_bench is only supported on macOS and iOS.");
}
