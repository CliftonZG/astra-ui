//! Runs the **exact same** `hello_astra` UI through `astra_app::run_app_with_renderer`
//! using a plugged-in direct native Metal [`AppRenderer`] strategy (OCP, zero `wgpu` rendering).
//!
//! Run with:
//! `cargo run --release -p astra-render-metal --example hello_astra_metal`

#[cfg(target_os = "macos")]
fn main() {
    use astra::prelude::*;
    use astra_app::{
        run_app_with_renderer, AppConfig, AppRenderer, FrameContext, PluginRegistry,
        RendererFactory,
    };
    use astra_render::EffectQuality;
    use astra_render_metal::{
        encode_display_list_quads_ring, encode_display_list_text_ring, srgb_to_linear,
        upload_atlas_r8, MetalBackend, MetalBufferRing, MetalSurface, QuadFrameParams,
        QuadPipeline, TextFrameParams, TextPipeline,
    };
    use metal::{MTLClearColor, MTLPixelFormat, Texture};
    use objc::runtime::{Object, YES};
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::Arc;
    use winit::window::Window;

    struct MetalAppRenderer {
        backend: MetalBackend,
        surface: MetalSurface,
        quads: QuadPipeline,
        text_pipe: TextPipeline,
        vertex_ring: MetalBufferRing,
        atlas_tex: Option<Texture>,
        atlas_size: (u64, u64),
        clear_srgb: (f64, f64, f64, f64),
    }

    impl AppRenderer for MetalAppRenderer {
        fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
            self.clear_srgb = (r, g, b, a);
        }

        fn set_effect_quality(&mut self, _quality: EffectQuality) {}

        fn on_resize(&mut self, width: u32, height: u32) {
            self.surface.resize(width, height);
        }

        fn render_frame(&mut self, frame: FrameContext<'_>) {
            let aw = u64::from(frame.text_engine.atlas().width());
            let ah = u64::from(frame.text_engine.atlas().height());
            if self.atlas_tex.is_none() || self.atlas_size != (aw, ah) {
                let tex = TextPipeline::create_atlas_texture(self.backend.device(), aw, ah);
                let atlas = frame.text_engine.atlas();
                upload_atlas_r8(&tex, aw, ah, atlas.pixels());
                self.atlas_tex = Some(tex);
                self.atlas_size = (aw, ah);
            }
            let atlas_tex = self.atlas_tex.as_ref().expect("atlas texture");

            let clear = MTLClearColor::new(
                f64::from(srgb_to_linear(self.clear_srgb.0 as f32)),
                f64::from(srgb_to_linear(self.clear_srgb.1 as f32)),
                f64::from(srgb_to_linear(self.clear_srgb.2 as f32)),
                self.clear_srgb.3,
            );
            let drawable = self.surface.drawable_size();
            let drawable_u64 = (u64::from(drawable.0), u64::from(drawable.1));
            let viewport = (frame.width, frame.height);
            let device = self.backend.device();
            let quads = &self.quads;
            let text_pipe = &self.text_pipe;
            let ring = &mut self.vertex_ring;
            ring.begin_frame();
            let dl = frame.display_list;
            let scale = frame.scale_factor;
            let default_style = frame.default_style;
            let text_engine = frame.text_engine;

            self.surface
                .present_clear(self.backend.command_queue(), clear, |encoder| {
                    let _ = encode_display_list_quads_ring(
                        device,
                        encoder,
                        quads,
                        ring,
                        QuadFrameParams {
                            list: dl,
                            viewport,
                            scale_factor: scale,
                            drawable_size: drawable_u64,
                        },
                    );
                    let _ = encode_display_list_text_ring(
                        device,
                        encoder,
                        text_pipe,
                        atlas_tex,
                        ring,
                        TextFrameParams {
                            list: dl,
                            text_engine,
                            default_style,
                            viewport,
                            scale_factor: scale,
                            drawable_size: drawable_u64,
                        },
                    );
                });
        }
    }

    struct MetalRendererFactory;

    impl RendererFactory for MetalRendererFactory {
        fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String> {
            let phys = window.inner_size();
            let backend = MetalBackend::new_headless().map_err(|e| e.to_string())?;
            let surface = MetalSurface::new(
                backend.device(),
                phys.width,
                phys.height,
                MTLPixelFormat::BGRA8Unorm_sRGB,
            );
            let quads = QuadPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)?;
            let text_pipe = TextPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)?;

            let handle = window.window_handle().map_err(|e| e.to_string())?;
            if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                use metal::foreign_types::ForeignType;
                let ns_view = appkit.ns_view.as_ptr().cast::<Object>();
                unsafe {
                    let layer_ptr: *mut Object = surface.layer().as_ptr().cast();
                    let _: () = msg_send![ns_view, setWantsLayer: YES];
                    let _: () = msg_send![ns_view, setLayer: layer_ptr];
                }
            }

            Ok(Box::new(MetalAppRenderer {
                backend,
                surface,
                quads,
                text_pipe,
                vertex_ring: MetalBufferRing::new(),
                atlas_tex: None,
                atlas_size: (0, 0),
                clear_srgb: (0.067, 0.075, 0.094, 1.0),
            }))
        }
    }

    let count = signal(0_i32);
    let doubled = memo(move || count.get() * 2);
    let notifications = signal(true);
    let compact = signal(false);
    let progress = signal(0.45_f32);

    let cfg = AppConfig::default()
        .title("Hello Astra App — Direct Metal Strategy")
        .size(620.0, 420.0);

    run_app_with_renderer(
        cfg,
        PluginRegistry::new(),
        Box::new(MetalRendererFactory),
        move || {
            let spacing = if compact.get() { 8.0 } else { 14.0 };
            let pct = (progress.get() * 100.0).round() as i32;

            col![spacing;
            txt!("Hello Astra App").font_size(26.0).bold(),
            txt!("Count: {}  (doubled: {})", count.get(), doubled.get()).font_size(15.0),
            row![10.0;
                button(" - ").style(ButtonStyle::Secondary).on_click(move || count.update(|n| *n -= 1)),
                button(" + Increment ").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
                button("Reset").style(ButtonStyle::Destructive).on_click(move || {
                    count.set(0);
                    progress.set(0.45);
                    notifications.set(true);
                    compact.set(false);
                }),
            ],
            switch_bind("Notifications", notifications),
            checkbox_bind("Compact spacing", compact),
            txt!("Progress: {pct}%").font_size(14.0),
            progress_bar(progress.get()),
            slider_bind(progress, 0.0, 1.0),
            row![10.0;
                button("-10%").style(ButtonStyle::Ghost).on_click(move || progress.update(|p| *p = (*p - 0.1).clamp(0.0, 1.0))),
                button("+10%").style(ButtonStyle::Secondary).on_click(move || progress.update(|p| *p = (*p + 0.1).clamp(0.0, 1.0))),
            ],
        ]
        .pad(28.0)
        },
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("hello_astra_metal example is only supported on macOS.");
}
