//! Live interactive macOS demo powered directly by `astra-render-metal` (zero `wgpu`, zero `naga`).
//!
//! Attaches `MetalSurface` directly to a `winit` `NSView` and renders Astra `DisplayList` commands
//! through `QuadPipeline` + `encode_display_list_quads` with real click & slider-drag state.
//!
//! Run with:
//! `cargo run --release -p astra-render-metal --example metal_window`

#[cfg(target_os = "macos")]
fn main() {
    use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
    use astra_render_metal::{
        encode_display_list_quads, encode_text_draw, push_metal_glyph_quad, upload_atlas_r8,
        MetalBackend, MetalSurface, MetalTextVertex, QuadPipeline, TextPipeline,
    };
    use astra_text::{FontStyle, TextEngine};
    use metal::{MTLClearColor, MTLPixelFormat, Texture};
    use objc::runtime::{Object, YES};
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::sync::Arc;
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::{ElementState, MouseButton, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    fn srgb_to_linear(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }

    fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorRgba {
        ColorRgba {
            r: srgb_to_linear(r),
            g: srgb_to_linear(g),
            b: srgb_to_linear(b),
            a,
        }
    }

    fn hit(rect: Rect, x: f32, y: f32) -> bool {
        x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height
    }

    const BTN_DEC: Rect = Rect { x: 48.0, y: 118.0, width: 72.0, height: 36.0 };
    const BTN_INC: Rect = Rect { x: 132.0, y: 118.0, width: 140.0, height: 36.0 };
    const BTN_RST: Rect = Rect { x: 284.0, y: 118.0, width: 96.0, height: 36.0 };
    const SWITCH_RECT: Rect = Rect { x: 48.0, y: 180.0, width: 44.0, height: 24.0 };
    const CHECK_RECT: Rect = Rect { x: 48.0, y: 224.0, width: 20.0, height: 20.0 };
    const SLIDER_RECT: Rect = Rect { x: 48.0, y: 304.0, width: 300.0, height: 28.0 };

    struct MetalWindowApp {
        window: Option<Arc<Window>>,
        backend: Option<MetalBackend>,
        surface: Option<MetalSurface>,
        quads: Option<QuadPipeline>,
        text_pipe: Option<TextPipeline>,
        atlas_tex: Option<Texture>,
        text_engine: TextEngine,
        logical_size: (f32, f32),
        scale: f64,
        cursor: (f32, f32),
        dragging_slider: bool,
        switch_on: bool,
        checked: bool,
        progress: f32,
    }

    impl MetalWindowApp {
        fn build_demo_scene(&self, w: f32, _h: f32) -> DisplayList {
            let mut dl = DisplayList::new();
            let card = rgba(0.11, 0.13, 0.17, 1.0);
            let border = rgba(0.24, 0.28, 0.35, 1.0);
            let accent = rgba(0.18, 0.49, 0.96, 1.0);
            let danger = rgba(0.86, 0.24, 0.26, 1.0);
            let track = rgba(0.20, 0.23, 0.29, 1.0);
            let off_bg = rgba(0.28, 0.31, 0.38, 1.0);
            let white = rgba(0.95, 0.97, 1.0, 1.0);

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

            // Buttons row (-10%, +10%, Reset)
            dl.push(DrawCommand::RoundedRect { rect: BTN_DEC, radius: 8.0, color: track });
            dl.push(DrawCommand::RoundedRect { rect: BTN_INC, radius: 8.0, color: accent });
            dl.push(DrawCommand::RoundedRect { rect: BTN_RST, radius: 8.0, color: danger });

            // Switch
            let sw_bg = if self.switch_on { accent } else { off_bg };
            let knob_x = if self.switch_on { 71.0 } else { 51.0 };
            dl.push(DrawCommand::RoundedRect { rect: SWITCH_RECT, radius: 12.0, color: sw_bg });
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(knob_x, 183.0, 18.0, 18.0), radius: 9.0, color: white });

            // Checkbox
            let chk_bg = if self.checked { accent } else { track };
            dl.push(DrawCommand::RoundedRect { rect: CHECK_RECT, radius: 5.0, color: chk_bg });
            dl.push(DrawCommand::StrokeRect { rect: CHECK_RECT, width: 1.0, color: border });

            // Progress bar & draggable slider
            let fill_w = (300.0 * self.progress.clamp(0.0, 1.0)).max(0.0);
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 274.0, 300.0, 8.0), radius: 4.0, color: track });
            if fill_w > 0.5 {
                dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 274.0, fill_w, 8.0), radius: 4.0, color: accent });
            }
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 314.0, 300.0, 6.0), radius: 3.0, color: track });
            if fill_w > 0.5 {
                dl.push(DrawCommand::RoundedRect { rect: Rect::new(48.0, 314.0, fill_w, 6.0), radius: 3.0, color: accent });
            }
            let thumb_x = (48.0 + fill_w - 9.0).clamp(39.0, 339.0);
            dl.push(DrawCommand::RoundedRect { rect: Rect::new(thumb_x, 308.0, 18.0, 18.0), radius: 9.0, color: white });
            dl
        }

        fn render(&mut self) {
            let (Some(backend), Some(surface), Some(quads), Some(text_pipe), Some(atlas_tex)) = (
                &self.backend,
                &self.surface,
                &self.quads,
                &self.text_pipe,
                &self.atlas_tex,
            ) else {
                return;
            };
            let dl = self.build_demo_scene(self.logical_size.0, self.logical_size.1);
            let vp = self.logical_size;
            let scale = self.scale as f32;
            let fg = rgba(0.95, 0.97, 1.0, 1.0);
            let muted = rgba(0.62, 0.68, 0.78, 1.0);
            let pct = (self.progress * 100.0).round() as i32;

            let mut text_verts: Vec<MetalTextVertex> = Vec::new();
            let mut label = |text: &str, x: f32, y: f32, size: f32, style: FontStyle, color: ColorRgba| {
                let shaped = self.text_engine.shape_line_cached(text, style, size, scale);
                for g in &shaped.glyphs {
                    let r = &g.region;
                    let rect = Rect::new(
                        x + g.x,
                        y + g.y,
                        r.width as f32 / scale,
                        r.height as f32 / scale,
                    );
                    push_metal_glyph_quad(&mut text_verts, rect, (r.u0, r.v0, r.u1, r.v1), vp, color);
                }
            };
            label("Astra Render Metal (Zero wgpu)", 48.0, 48.0, 22.0, FontStyle::SansBold, fg);
            label("-10%", 64.0, 128.0, 14.0, FontStyle::SansMedium, fg);
            label("+10%", 182.0, 128.0, 14.0, FontStyle::SansBold, fg);
            label("Reset", 312.0, 128.0, 14.0, FontStyle::SansMedium, fg);
            label("Notifications", 104.0, 184.0, 14.0, FontStyle::Sans, fg);
            label("Compact spacing", 80.0, 226.0, 14.0, FontStyle::Sans, fg);
            label(&format!("Progress: {pct}%"), 48.0, 250.0, 13.0, FontStyle::Sans, muted);

            if self.text_engine.atlas().is_dirty() {
                let atlas = self.text_engine.atlas();
                upload_atlas_r8(atlas_tex, u64::from(atlas.width()), u64::from(atlas.height()), atlas.pixels());
                self.text_engine.atlas_mut().clear_dirty();
            }

            let clear = MTLClearColor::new(
                f64::from(srgb_to_linear(0.067)),
                f64::from(srgb_to_linear(0.075)),
                f64::from(srgb_to_linear(0.094)),
                1.0,
            );
            let drawable = surface.drawable_size();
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
                encode_text_draw(backend.device(), encoder, text_pipe, atlas_tex, &text_verts);
            });
        }

        fn update_slider(&mut self, x: f32) {
            self.progress = ((x - SLIDER_RECT.x) / SLIDER_RECT.width).clamp(0.0, 1.0);
            self.render();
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
            let text_pipe = TextPipeline::new(backend.device(), MTLPixelFormat::BGRA8Unorm_sRGB)
                .expect("compile MSL text pipeline");
            let atlas = self.text_engine.atlas();
            let atlas_tex = TextPipeline::create_atlas_texture(
                backend.device(),
                u64::from(atlas.width()),
                u64::from(atlas.height()),
            );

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
            self.text_pipe = Some(text_pipe);
            self.atlas_tex = Some(atlas_tex);
            event_loop.set_control_flow(ControlFlow::Wait);
            self.render();
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Focused(false) => {
                    self.dragging_slider = false;
                }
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
                WindowEvent::CursorMoved { position, .. } => {
                    let x = position.x as f32 / self.scale as f32;
                    let y = position.y as f32 / self.scale as f32;
                    self.cursor = (x, y);
                    if self.dragging_slider {
                        self.update_slider(x);
                    }
                }
                WindowEvent::MouseInput {
                    state: ElementState::Released,
                    button: MouseButton::Left,
                    ..
                } => {
                    self.dragging_slider = false;
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    button: MouseButton::Left,
                    ..
                } => {
                    let (x, y) = self.cursor;
                    if hit(SLIDER_RECT, x, y) {
                        self.dragging_slider = true;
                        self.update_slider(x);
                    } else if hit(SWITCH_RECT, x, y) {
                        self.switch_on = !self.switch_on;
                        self.render();
                    } else if hit(CHECK_RECT, x, y) {
                        self.checked = !self.checked;
                        self.render();
                    } else if hit(BTN_DEC, x, y) {
                        self.progress = (self.progress - 0.1).clamp(0.0, 1.0);
                        self.render();
                    } else if hit(BTN_INC, x, y) {
                        self.progress = (self.progress + 0.1).clamp(0.0, 1.0);
                        self.render();
                    } else if hit(BTN_RST, x, y) {
                        self.progress = 0.45;
                        self.switch_on = true;
                        self.checked = true;
                        self.render();
                    }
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
        text_pipe: None,
        atlas_tex: None,
        text_engine: TextEngine::new(),
        logical_size: (620.0, 420.0),
        scale: 2.0,
        cursor: (0.0, 0.0),
        dragging_slider: false,
        switch_on: true,
        checked: true,
        progress: 0.45,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}

#[cfg(not(target_os = "macos"))]
fn main() {
    println!("metal_window example is only supported on macOS.");
}
