//! Interactive native macOS/Desktop GUI showcase powered by Astra UI + wgpu + winit.
//!
//! Run with:
//! `cargo run -p astra-render-wgpu --example counter_gui`

use astra_devtools::DevToolsInspector;
use astra_reactive::{Memo, ReactiveRuntime, Signal};
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, RenderBackend, RenderTree};
use astra_render_wgpu::{measure_text_width, WgpuBackend};
use astra_style_layout::{Color, ThemeTokens};
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum HitButton {
    Increment,
    Decrement,
    Reset,
    ToggleTheme,
    ToggleDevTools,
}

struct ButtonHitBox {
    id: HitButton,
    rect: Rect,
}

struct AstraShowcaseApp {
    window: Option<Arc<Window>>,
    backend: Option<WgpuBackend>,
    logical_size: (f32, f32),
    scale_factor: f64,
    cursor_pos: (f32, f32),
    hovered: Option<HitButton>,
    hit_boxes: Vec<ButtonHitBox>,

    // Real Astra reactive state
    count: Signal<i32>,
    doubled: Memo<i32>,
    dark_mode: Signal<bool>,
    show_devtools: Signal<bool>,

    // Real Astra retained render tree & devtools profiler
    render_tree: RenderTree,
    devtools: DevToolsInspector,
    frame_index: u64,
    header_dirty: bool,
    counter_dirty: bool,
    buttons_dirty: bool,
    devtools_dirty: bool,
}

impl AstraShowcaseApp {
    fn new() -> Self {
        let rt = ReactiveRuntime::new();
        let root = rt.create_scope(None);
        let count = Signal::new(&rt, 0);
        let doubled = Memo::new(&rt, root, {
            let count = count.clone();
            move || count.get() * 2
        });
        let dark_mode = Signal::new(&rt, true);
        let show_devtools = Signal::new(&rt, true);

        let mut render_tree = RenderTree::new();
        render_tree.insert(1, Rect::new(0.0, 0.0, 960.0, 120.0), None);
        render_tree.insert(2, Rect::new(0.0, 0.0, 960.0, 190.0), None);
        render_tree.insert(3, Rect::new(0.0, 0.0, 960.0, 140.0), None);
        render_tree.insert(4, Rect::new(0.0, 0.0, 960.0, 130.0), None);

        Self {
            window: None,
            backend: None,
            logical_size: (960.0, 640.0),
            scale_factor: 1.0,
            cursor_pos: (0.0, 0.0),
            hovered: None,
            hit_boxes: Vec::new(),
            count,
            doubled,
            dark_mode,
            show_devtools,
            render_tree,
            devtools: DevToolsInspector::new(),
            frame_index: 0,
            header_dirty: true,
            counter_dirty: true,
            buttons_dirty: true,
            devtools_dirty: true,
        }
    }

    fn c(color: Color) -> ColorRgba {
        ColorRgba {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }
    }

    fn mark_all_dirty(&mut self) {
        self.header_dirty = true;
        self.counter_dirty = true;
        self.buttons_dirty = true;
        self.devtools_dirty = true;
    }

    fn request_redraw(&self) {
        if let Some(ref w) = self.window {
            w.request_redraw();
        }
    }

    fn trigger_button(&mut self, btn: HitButton) {
        match btn {
            HitButton::Increment => {
                self.count.update(|n| *n += 1);
                self.counter_dirty = true;
                self.devtools_dirty = true;
            }
            HitButton::Decrement => {
                self.count.update(|n| *n -= 1);
                self.counter_dirty = true;
                self.devtools_dirty = true;
            }
            HitButton::Reset => {
                self.count.set(0);
                self.counter_dirty = true;
                self.devtools_dirty = true;
            }
            HitButton::ToggleTheme => {
                self.dark_mode.update(|d| *d = !*d);
                self.mark_all_dirty();
            }
            HitButton::ToggleDevTools => {
                self.show_devtools.update(|s| *s = !*s);
                self.buttons_dirty = true;
                self.devtools_dirty = true;
            }
        }
        self.request_redraw();
    }

}

impl ApplicationHandler for AstraShowcaseApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Astra UI — Live GPU Showcase (wgpu + Metal)")
            .with_inner_size(winit::dpi::LogicalSize::new(960.0, 640.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        self.scale_factor = window.scale_factor();
        let phys = window.inner_size();
        self.logical_size = (
            phys.width as f32 / self.scale_factor as f32,
            phys.height as f32 / self.scale_factor as f32,
        );
        let backend = WgpuBackend::new(Arc::clone(&window)).expect("init wgpu backend");
        self.window = Some(window);
        self.backend = Some(backend);
        self.mark_all_dirty();
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(ref mut backend) = self.backend {
                    backend.on_resize(new_size.width, new_size.height);
                }
                self.logical_size = (
                    new_size.width as f32 / self.scale_factor as f32,
                    new_size.height as f32 / self.scale_factor as f32,
                );
                self.mark_all_dirty();
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let lx = position.x as f32 / self.scale_factor as f32;
                let ly = position.y as f32 / self.scale_factor as f32;
                self.cursor_pos = (lx, ly);
                let next_hover = self
                    .hit_boxes
                    .iter()
                    .find(|b| {
                        lx >= b.rect.x
                            && lx <= b.rect.x + b.rect.width
                            && ly >= b.rect.y
                            && ly <= b.rect.y + b.rect.height
                    })
                    .map(|b| b.id);
                if next_hover != self.hovered {
                    self.hovered = next_hover;
                    self.buttons_dirty = true;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(btn) = self.hovered {
                    self.trigger_button(btn);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Named(NamedKey::Space) => self.trigger_button(HitButton::Increment),
                    Key::Character(ref s) => match s.as_str() {
                        "+" | "=" => self.trigger_button(HitButton::Increment),
                        "-" | "_" => self.trigger_button(HitButton::Decrement),
                        "r" | "R" => self.trigger_button(HitButton::Reset),
                        "t" | "T" => self.trigger_button(HitButton::ToggleTheme),
                        "d" | "D" => self.trigger_button(HitButton::ToggleDevTools),
                        _ => {}
                    },
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                self.rebuild_and_present();
            }
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = AstraShowcaseApp::new();
    event_loop.run_app(&mut app).expect("run event loop");
}

#[path = "counter_gui/render.rs"]
mod render;
