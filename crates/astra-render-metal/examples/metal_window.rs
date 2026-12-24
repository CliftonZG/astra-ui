//! Live windowed native macOS demo powered directly by `astra-render-metal` (zero `wgpu`, zero `naga`).
//!
//! Attaches `MetalSurface` directly to a `winit` `NSView` and renders Astra `DisplayList` commands
//! through `QuadPipeline` + `encode_display_list_quads`.
//!
//! Run with:
//! `cargo run --release -p astra-render-metal --example metal_window`

#[cfg(target_os = "macos")]
fn main() {
    use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
    use astra_render_metal::{encode_display_list_quads, MetalBackend, MetalSurface, QuadPipeline};
    use metal::{MTLClearColor, MTLPixelFormat};
    use objc::runtime::{Object, YES};
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::Arc;
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    struct MetalWindowApp {
        window: Option<Arc<Window>>,
        backend: Option<MetalBackend>,
        surface: Option<MetalSurface>,
        quads: Option<QuadPipeline>,
        logical_size: (f32, f32),
        scale: f64,
    }

    impl MetalWindowApp {
        fn build_demo_scene(w: f32, _h: f32) -> DisplayList {
            let mut dl = DisplayList::new();
            let card = ColorRgba { r: 0.11, g: 0.13, b: 0.17, a: 1.0 };
            let border = ColorRgba { r: 0.22, g: 0.26, b: 0.33, a: 1.0 };
            let accent = ColorRgba { r: 0.18, g: 0.49, b: 0.96, a: 1.0 };
            let danger = ColorRgba { r: 0.86, g: 0.24, b: 0.26, a: 1.0 };
            let track = ColorRgba { r: 0.18, g: 0.21, b: 0.27, a: 1.0 };
            let white = ColorRgba { r: 0.95, g: 0.97, b: 1.0, a: 1.0 };

            // Card container
            let card_rect = Rect::new(28.0, 28.0, (w - 56.0).max(200.0), 340.0);
            dl.push(DrawCommand::RoundedRect { rect: card_rect, radius: 14.0, color: card });
            dl.push(DrawCommand::StrokeRect { rect: card_rect, width: 1.0, color: border });
            dl.push(DrawCommand::Hairline {
                x0: 48.0,
                y0: 96.0,
                x1: (w - 48.0).max(220.0),
                y1: 96.0,
                color: border,
            });

            // Buttons row
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 118.0, 72.0, 36.0), radius: 8.0, color: track });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(132.0, 118.0, 140.0, 36.0), radius: 8.0, color: accent });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(284.0, 118.0, 96.0, 36.0), radius: 8.0, color: danger });

            // Switch + Checkbox
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 180.0, 44.0, 24.0), radius: 12.0, color: accent });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(71.0, 183.0, 18.0, 18.0), radius: 9.0, color: white });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 224.0, 20.0, 20.0), radius: 5.0, color: accent });

            // Progress bar & slider
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 274.0, 300.0, 8.0), radius: 4.0, color: track });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 274.0, 180.0, 8.0), radius: 4.0, color: accent });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 314.0, 300.0, 6.0), radius: 3.0, color: track });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 314.0, 135.0, 6.0), radius: 3.0, color: accent });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(174.0, 308.0, 18.0, 18.0), radius: 9.0, color: white });
            dl
        }

        fn render(&self) {
            let (Some(backend), Some(surface), Some(quads)) =
                (&self.backend, &self.surface, &self.quads)
            else {
                return;
            };
            let dl = Self::build_demo_scene(self.logical_size.0, self.logical_size.1);
            let clear = MTLClearColor::new(0.067, 0.075, 0.094, 1.0);
            let drawable = surface.drawable_size();
            let scale = self.scale as f32;
            let vp = self.logical_size;
            surface.present_clear(backend.command_queue(), clear, |encoder| {
                let _ = encode_display_list_quads(
                    backend.device(),
                    encoder,
                    quads,
                    &dl,
                    vp,
                    scale,
                    (u64::from(drawable.0), u64::from(drawable.1)),
                );
            });
        }
    }

    impl ApplicationHandler for MetalWindowApp {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let attrs = Window::default_attributes()
                .with_title("Astra Render Metal — Direct NSView (Zero wgpu)")
                .with_inner_size(LogicalSize::new(620.0, 420.0));
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
            let scale = window.scale_factor();
            let phys = window.inner_size();
            let backend = MetalBackend::new_headless().expect("init Metal device");
            let surface =
                MetalSurface::new(backend.device(), phys.width, phys.height, MTLPixelFormat::BGRA8Unorm_sRGB);
            let quads = QuadPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL quad pipeline");

            // Attach CAMetalLayer directly to the winit NSView.
            let handle = window.window_handle().expect("window handle");
            if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
                use metal::foreign_types::ForeignType;
                let ns_view = appkit.ns_view.as_ptr().cast::<Object>();
                unsafe {
                    let layer_ptr: *mut Object = surface.layer().as_ptr().cast();
                    let _: () = msg_send![ns_view, setWantsLayer: YES];
                    let _: () = msg_send![ns_view, setLayer: layer_ptr];
                }
            }

            self.logical_size = (phys.width as f32 / scale as f32, phys.height as f32 / scale as f32);
            self.scale = scale;
            self.window = Some(window);
            self.backend = Some(backend);
            self.surface = Some(surface);
            self.quads = Some(quads);
            event_loop.set_control_flow(ControlFlow::Wait);
            self.render();
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(sz) => {
                    if let Some(ref mut surface) = self.surface {
                        surface.resize(sz.width, sz.height);
                    }
                    self.logical_size = (
                        sz.width as f32 / self.scale as f32,
                        sz.height as f32 / self.scale as f32,
                    );
                    self.render();
                }
                WindowEvent::RedrawRequested => self.render(),
                _ => {}
            }
        }
    }

    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = MetalWindowApp {
        window: None,
        backend: None,
        surface: None,
        quads: None,
        logical_size: (620.0, 420.0),
        scale: 2.0,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("metal_window example is only supported on macOS.");
}
