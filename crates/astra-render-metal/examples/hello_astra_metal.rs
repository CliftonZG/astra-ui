//! Runs the **exact same** `hello_astra` UI through `astra_app::run_app_with_renderer`
//! using [`astra_render_metal::MetalWindowRenderer`] (unified painter-order Metal backend).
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
    use astra_render_metal::MetalWindowRenderer;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::Arc;
    use winit::window::Window;

    struct MetalAppRenderer(MetalWindowRenderer);

    impl AppRenderer for MetalAppRenderer {
        fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
            self.0.set_clear_color(r, g, b, a);
        }

        fn set_effect_quality(&mut self, quality: EffectQuality) {
            self.0.set_effect_quality(quality);
        }

        fn on_resize(&mut self, width: u32, height: u32) {
            self.0.resize(width, height);
        }

        fn render_frame(&mut self, frame: FrameContext<'_>) {
            let _ = self.0.render_display_list(
                frame.display_list,
                frame.text_engine,
                (frame.width, frame.height),
                frame.scale_factor,
                frame.default_style,
            );
        }
    }

    struct MetalRendererFactory;

    impl RendererFactory for MetalRendererFactory {
        fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String> {
            let phys = window.inner_size();
            let renderer = MetalWindowRenderer::new(phys.width, phys.height)?;
            let handle = window.window_handle().map_err(|e| e.to_string())?;
            if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                unsafe { renderer.attach_to_ns_view(appkit.ns_view.as_ptr()) };
            }
            Ok(Box::new(MetalAppRenderer(renderer)))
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
