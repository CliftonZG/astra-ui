//! High-level one-call GPU window runner hiding `winit`, `wgpu`, layout, and hit-testing boilerplate.
//!
//! Apps simply provide a `build` closure returning any [`View`] and register click handlers
//! via [`ActionContext::on`]. Idle frames use `ControlFlow::Wait` (zero CPU wakeups).

use crate::backend::WgpuBackend;
use astra_render::{ColorRgba, DisplayList, DrawCommand, EffectQuality, Rect, RenderBackend};
use astra_text::FontStyle;
use astra_widgets::{View, ViewNode};
use std::collections::HashMap;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

/// Window and rendering defaults for [`run_app`].
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub dark_mode: bool,
    pub effect_quality: EffectQuality,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: "Astra UI App".into(),
            width: 720.0,
            height: 480.0,
            dark_mode: true,
            effect_quality: EffectQuality::Ultra,
        }
    }
}

impl AppConfig {
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width.max(120.0);
        self.height = height.max(80.0);
        self
    }

    #[must_use]
    pub fn dark_mode(mut self, dark: bool) -> Self {
        self.dark_mode = dark;
        self
    }

    #[must_use]
    pub fn effect_quality(mut self, quality: EffectQuality) -> Self {
        self.effect_quality = quality;
        self
    }
}

/// Action handler registry populated during each view build.
#[derive(Default)]
pub struct ActionContext {
    handlers: HashMap<String, Box<dyn FnMut()>>,
    sliders: HashMap<String, Box<dyn FnMut(f32)>>,
}

impl ActionContext {
    /// Registers a click/activate callback for views tagged with `.on_click_id(id)`.
    pub fn on(&mut self, id: impl Into<String>, handler: impl FnMut() + 'static) {
        self.handlers.insert(id.into(), Box::new(handler));
    }

    /// Registers a normalized value (`0.0..=1.0`) drag callback for sliders tagged with `.on_click_id(id)`.
    pub fn on_slider(&mut self, id: impl Into<String>, handler: impl FnMut(f32) + 'static) {
        self.sliders.insert(id.into(), Box::new(handler));
    }

    fn clear(&mut self) {
        self.handlers.clear();
        self.sliders.clear();
    }

    fn fire(&mut self, id: &str) -> bool {
        if let Some(cb) = self.handlers.get_mut(id) {
            cb();
            true
        } else {
            false
        }
    }

    fn fire_slider(&mut self, id: &str, value: f32) -> bool {
        if let Some(cb) = self.sliders.get_mut(id) {
            cb(value.clamp(0.0, 1.0));
            true
        } else {
            false
        }
    }
}

struct HitTarget {
    rect: Rect,
    action_id: String,
    is_slider: bool,
}

struct RunnerPalette {
    bg: ColorRgba,
    surface: ColorRgba,
    border: ColorRgba,
    fg: ColorRgba,
    accent: ColorRgba,
}

impl RunnerPalette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgba(0.067, 0.075, 0.094, 1.0),
                surface: rgba(0.13, 0.145, 0.18, 1.0),
                border: rgba(0.24, 0.27, 0.33, 1.0),
                fg: rgba(0.92, 0.94, 0.97, 1.0),
                accent: rgba(0.24, 0.53, 0.97, 1.0),
            }
        } else {
            Self {
                bg: rgba(0.975, 0.98, 0.99, 1.0),
                surface: rgba(1.0, 1.0, 1.0, 1.0),
                border: rgba(0.80, 0.83, 0.88, 1.0),
                fg: rgba(0.10, 0.12, 0.16, 1.0),
                accent: rgba(0.16, 0.47, 0.91, 1.0),
            }
        }
    }
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorRgba {
    ColorRgba { r, g, b, a }
}

struct ManagedApp<B> {
    config: AppConfig,
    build: B,
    actions: ActionContext,
    window: Option<Arc<Window>>,
    backend: Option<WgpuBackend>,
    size: (f32, f32),
    scale_factor: f64,
    cursor: (f32, f32),
    hits: Vec<HitTarget>,
    dragging_slider: Option<(String, Rect)>,
    occluded: bool,
}

impl<V: View, B: FnMut(&mut ActionContext) -> V> ManagedApp<B> {
    fn is_window_idle(&self) -> bool {
        self.occluded
            || self.size.0 <= 0.0
            || self.size.1 <= 0.0
            || self
                .window
                .as_ref()
                .and_then(|w| w.is_minimized())
                .unwrap_or(false)
    }

    fn render_now(&mut self) {
        if self.is_window_idle() {
            return;
        }
        let Some(ref mut backend) = self.backend else {
            return;
        };
        let (w, h) = self.size;
        let pal = RunnerPalette::for_mode(self.config.dark_mode);
        backend.set_clear_color(pal.bg.r as f64, pal.bg.g as f64, pal.bg.b as f64, 1.0);
        backend.set_effect_quality(self.config.effect_quality);

        astra_widgets::clear_click_handlers();
        self.actions.clear();
        let view = (self.build)(&mut self.actions);
        let mut next_id = 1u64;
        let root = view.into_node(&mut next_id);

        let mut dl = DisplayList::new();
        self.hits.clear();
        layout_and_paint(&root, 0.0, 0.0, w, &pal, &mut dl, &mut self.hits);

        backend.begin_backdrop();
        backend.begin_overlay();
        backend.submit_backdrop_styled(&dl, w, h, FontStyle::Sans);
        backend.present_full_backdrop();
    }
}

impl<V: View, B: FnMut(&mut ActionContext) -> V> ApplicationHandler for ManagedApp<B> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.config.title)
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        self.scale_factor = window.scale_factor();
        let phys = window.inner_size();
        self.size = (
            phys.width as f32 / self.scale_factor as f32,
            phys.height as f32 / self.scale_factor as f32,
        );
        let backend = WgpuBackend::new(Arc::clone(&window)).expect("create wgpu backend");
        self.window = Some(window);
        self.backend = Some(backend);
        event_loop.set_control_flow(ControlFlow::Wait);
        self.render_now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Occluded(occ) => {
                self.occluded = occ;
                if !occ {
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if sz.width == 0 || sz.height == 0 {
                    self.size = (0.0, 0.0);
                    return;
                }
                if let Some(ref mut b) = self.backend {
                    b.on_resize(sz.width, sz.height);
                }
                self.size = (
                    sz.width as f32 / self.scale_factor as f32,
                    sz.height as f32 / self.scale_factor as f32,
                );
                self.render_now();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / self.scale_factor as f32;
                let y = position.y as f32 / self.scale_factor as f32;
                self.cursor = (x, y);
                if let Some((id, rect)) = self.dragging_slider.clone() {
                    let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                    if self.actions.fire_slider(&id, frac) {
                        self.render_now();
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging_slider = None;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor;
                let clicked = self
                    .hits
                    .iter()
                    .rev()
                    .find(|t| {
                        x >= t.rect.x
                            && x <= t.rect.x + t.rect.width
                            && y >= t.rect.y
                            && y <= t.rect.y + t.rect.height
                    })
                    .map(|t| (t.action_id.clone(), t.rect, t.is_slider));
                if let Some((id, rect, is_slider)) = clicked {
                    if is_slider {
                        let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                        self.dragging_slider = Some((id.clone(), rect));
                        if self.actions.fire_slider(&id, frac) {
                            self.render_now();
                        }
                    } else if self.actions.fire(&id) || astra_widgets::invoke_click_handler(&id) {
                        self.render_now();
                    }
                }
            }
            WindowEvent::RedrawRequested if !self.is_window_idle() => self.render_now(),
            _ => {}
        }
    }
}

mod legacy_paint;
use legacy_paint::layout_and_paint;

/// Launches a native GPU window running a declarative Astra UI app with zero boilerplate.
pub fn run_app<V: View>(config: AppConfig, build: impl FnMut(&mut ActionContext) -> V + 'static) {
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = ManagedApp {
        config,
        build,
        actions: ActionContext::default(),
        window: None,
        backend: None,
        size: (720.0, 480.0),
        scale_factor: 2.0,
        cursor: (0.0, 0.0),
        hits: Vec::new(),
        dragging_slider: None,
        occluded: false,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}
