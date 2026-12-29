//! Unified application runner driving the real [`astra::AstraApp`] 7-stage pipeline over `wgpu`.
//!
//! Unlike the legacy fallback painter in `astra-render-wgpu::app_runner`, `astra-app` sits
//! above both `astra` and `astra-render-wgpu` so every frame runs through real Flexbox layout,
//! real text shaping, real widget painting, real hit-testing, and `on_click(|| ...)` closures.

pub mod capabilities;
pub mod haptics;
#[cfg(target_os = "macos")]
pub mod macos_menu;
pub mod menu;
pub mod multi_window;
pub mod overlay;
pub mod plugin;
pub mod protocol;
pub mod security;
pub mod windows;
pub use capabilities::{CapabilityPolicy, CapabilitySet, Permission};
pub use haptics::{trigger_haptic, HapticPattern};
#[cfg(target_os = "macos")]
pub use macos_menu::{
    build_ns_menu, clear_menu_action_handler, install_macos_menu_bar, set_menu_action_handler,
    MacOsTray,
};
pub use menu::{MenuItem, TrayConfig};
pub use multi_window::MultiWindowApp;
pub use overlay::OverlayWindowConfig;
pub use plugin::{AstraPlugin, PluginRegistry};
pub use protocol::ProtocolRegistry;
pub use windows::{WindowEntry, WindowManager};

#[cfg(feature = "accesskit")]
pub mod a11y;
pub mod host;
pub mod input;
mod automation_bridge;
mod clipboard;
mod wake;
pub use wake::{frame_time, request_animation_frame, set_app_theme, wake, window_size};
/// Font slots for [`AppConfig::font`].
pub use astra_text::FontStyle;

use astra::events::{KeyMods, UiEvent};
use astra::text_input::TextInputEvent;
use astra::AstraApp;
use astra_render::{DisplayList, EffectQuality, Rect, RenderBackend};
use astra_render_wgpu::WgpuBackend;
use astra_style_layout::{Constraints, StyleSheet, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{
    clear_click_handlers, invoke_click_handler, invoke_slider_handler, is_slider_action, View,
};
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

/// Per-frame render payload passed to any [`AppRenderer`] strategy.
pub struct FrameContext<'a> {
    pub display_list: &'a DisplayList,
    pub width: f32,
    pub height: f32,
    pub scale_factor: f32,
    pub default_style: FontStyle,
    pub text_engine: &'a mut TextEngine,
}

/// Strategy trait decoupling the internal managed app from any concrete GPU backend (OCP).
///
/// New backends (Metal, Vulkan, DX12, software) implement this trait in their own crate
/// and plug into [`run_app_with_renderer`] without modifying `astra-app`.
pub trait AppRenderer {
    fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64);
    fn set_effect_quality(&mut self, quality: EffectQuality);
    fn on_resize(&mut self, width: u32, height: u32);
    fn render_frame(&mut self, frame: FrameContext<'_>);
}

/// Factory strategy creating an [`AppRenderer`] once a native [`Window`] is ready.
pub trait RendererFactory {
    fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String>;
}

impl AppRenderer for WgpuBackend {
    fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        WgpuBackend::set_clear_color(self, r, g, b, a);
    }

    fn set_effect_quality(&mut self, quality: EffectQuality) {
        WgpuBackend::set_effect_quality(self, quality);
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        RenderBackend::on_resize(self, width, height);
    }

    fn render_frame(&mut self, frame: FrameContext<'_>) {
        for img in astra_render::take_pending_rgba_images() {
            self.upload_image(img.id, img.width, img.height, &img.rgba);
        }
        self.begin_backdrop();
        self.begin_overlay();
        self.swap_text_engine(frame.text_engine);
        self.submit_overlay_styled(
            frame.display_list,
            frame.width,
            frame.height,
            frame.default_style,
        );
        self.present_full_backdrop();
        self.swap_text_engine(frame.text_engine);
    }
}

/// Default [`RendererFactory`] producing the cross-platform [`WgpuBackend`].
pub struct WgpuRendererFactory;

impl RendererFactory for WgpuRendererFactory {
    fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String> {
        WgpuBackend::new(window)
            .map(|b| Box::new(b) as Box<dyn AppRenderer>)
            .map_err(|e| e.to_string())
    }
}

/// Window and theme configuration for [`run_app`].
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub min_size: Option<(f32, f32)>,
    pub dark_mode: bool,
    /// Explicit startup theme. When `None`, `dark_mode` selects the stock dark/light tokens; when
    /// `Some`, these tokens are used verbatim (e.g. an app's own palette). Runtime changes go
    /// through [`set_app_theme`].
    pub theme: Option<ThemeTokens>,
    pub effect_quality: EffectQuality,
    /// Fonts to bind before the first frame: `(slot, file bytes, wght)`. See [`AppConfig::font`].
    pub fonts: Vec<(FontStyle, Vec<u8>, Option<f32>)>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: "Astra App".into(),
            width: 720.0,
            height: 480.0,
            min_size: None,
            dark_mode: true,
            theme: None,
            effect_quality: EffectQuality::Ultra,
            fonts: Vec::new(),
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
        self.width = width.max(240.0);
        self.height = height.max(160.0);
        self
    }

    #[must_use]
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = Some((width.max(1.0), height.max(1.0)));
        self
    }

    #[must_use]
    pub fn dark_mode(mut self, dark: bool) -> Self {
        self.dark_mode = dark;
        self
    }

    /// Start with an explicit theme (an app's own palette) instead of the stock dark/light tokens.
    #[must_use]
    pub fn theme(mut self, theme: ThemeTokens) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Bind a font file to a slot (`Sans`, `SansMedium`, `SansBold`, `Display`, …) instead of the
    /// system face; a variable font renders at `weight` on its `wght` axis. Invalid bytes are
    /// ignored, keeping the system face.
    #[must_use]
    pub fn font(mut self, style: FontStyle, bytes: Vec<u8>, weight: Option<f32>) -> Self {
        self.fonts.push((style, bytes, weight));
        self
    }
}

struct ManagedApp<B> {
    modifiers: ModifiersState,
    config: AppConfig,
    build: B,
    astra: AstraApp,
    window: Option<Arc<Window>>,
    renderer_factory: Option<Box<dyn RendererFactory>>,
    backend: Option<Box<dyn AppRenderer>>,
    size: (f32, f32),
    scale_factor: f64,
    cursor: (f32, f32),
    last_cursor_icon: winit::window::CursorIcon,
    dragging_slider: Option<(String, Rect)>,
    occluded: bool,
    plugins: PluginRegistry,
    /// When the app started, for the per-frame animation clock (`frame_time`).
    started: std::time::Instant,
    /// The last build asked for another animation frame; the loop keeps drawing while true.
    animating: bool,
    /// Cached IME cursor rect last pushed to the OS window (avoids redundant platform calls).
    last_ime_rect: Option<Rect>,
    /// Opt-in loopback automation bridge enabled when `ASTRA_DEVTOOLS_PORT` is set.
    automation: automation_bridge::AutomationState,
    /// Native OS screen-reader adapter (VoiceOver / Narrator / Orca) when built with `accesskit`.
    #[cfg(feature = "accesskit")]
    a11y: Option<a11y::A11yBridge>,
}

impl<V: View, B: FnMut() -> V> ManagedApp<B> {
    fn is_idle(&self) -> bool {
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
        if self.is_idle() {
            return;
        }
        let (w, h) = self.size;
        let Some(ref mut backend) = self.backend else {
            return;
        };

        backend.set_effect_quality(self.config.effect_quality);

        // Build FIRST, then apply any theme the build requested via `set_app_theme`, so a runtime
        // dark/light switch takes effect on the SAME frame that flips it. Applying the pending
        // theme before the build lagged it by one frame: the toggle frame painted the new palette
        // with the previous theme's colors (the "label turns gray until you navigate away and
        // back" bug), and nothing forced a corrective repaint until the next full rebuild.
        clear_click_handlers();
        wake::set_window_size((w, h));
        let now_secs = self.started.elapsed().as_secs_f32();
        wake::set_frame_time(now_secs);
        let (_, reduced_motion) = astra::prelude::paint_animation_phase();
        astra::prelude::set_paint_animation_phase(now_secs, reduced_motion);
        let view = (self.build)();
        // The build calls `request_animation_frame` while an animation is still moving; keep that
        // flag so the loop below schedules the next frame.
        self.animating = wake::take_want_frame();
        if let Some(theme) = wake::take_pending_theme() {
            self.astra.set_theme(theme);
        }

        let bg = self.astra.theme.background;
        backend.set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);

        let bounds = Constraints {
            max_width: w,
            max_height: h,
        };
        let _ = self.astra.mount_and_render(view, bounds);

        #[cfg(feature = "accesskit")]
        if let Some(a11y) = self.a11y.as_mut() {
            a11y.sync_if_active(
                &self.astra.semantics,
                &self.config.title,
                self.astra.hit_targets.focused_id(),
            );
        }

        let ime_rect = self.astra.focused_ime_cursor_rect();
        if ime_rect != self.last_ime_rect {
            self.last_ime_rect = ime_rect;
            if let (Some(window), Some(r)) = (self.window.as_ref(), ime_rect) {
                window.set_ime_cursor_area(
                    winit::dpi::LogicalPosition::new(r.x, r.y),
                    winit::dpi::LogicalSize::new(r.width.max(1.0), r.height.max(1.0)),
                );
            }
        }

        let dl = self.astra.display_list().clone();
        backend.render_frame(FrameContext {
            display_list: &dl,
            width: w,
            height: h,
            scale_factor: self.scale_factor as f32,
            default_style: FontStyle::Sans,
            text_engine: &mut self.astra.text_engine,
        });

        // An animating frame schedules the next one, so a running tween or hover transition keeps
        // drawing without input. A still frame leaves the loop in Wait, so an idle app costs nothing.
        if (self.animating || astra::prelude::has_active_hover_transitions()) && !self.occluded {
            if let Some(window) = self.window.as_ref() {
                window.request_redraw();
            }
        }
    }
}

impl<V: View, B: FnMut() -> V> ManagedApp<B> {
    /// Route a normalized input event, run the handler it activates, and repaint.
    fn dispatch(&mut self, event: UiEvent) {
        let outcome = self.astra.dispatch_event(event);
        let ran = outcome.action.as_deref().is_some_and(invoke_click_handler);
        if ran || outcome.needs_redraw {
            self.render_now();
        }
    }
}

impl<V: View, B: FnMut() -> V> ApplicationHandler for ManagedApp<B> {
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, (): ()) {
        wake::consumed();
        if self.automation.has_server() {
            self.poll_devtools();
        }
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut spec = host::HostedWindowSpec::desktop(
            &self.config.title,
            self.config.width as f64,
            self.config.height as f64,
        )
        .with_unified_titlebar(false)
        .with_vibrancy(false)
        .with_initially_hidden(cfg!(feature = "accesskit"));
        spec.min_size = self.config.min_size.map(|(w, h)| (w as f64, h as f64));
        let window = host::create_hosted_window(event_loop, spec).expect("create window");
        self.scale_factor = window.scale_factor();
        let phys = window.inner_size();
        self.size = (
            phys.width as f32 / self.scale_factor as f32,
            phys.height as f32 / self.scale_factor as f32,
        );
        let mut factory = self.renderer_factory.take().expect("renderer factory");
        let backend = factory
            .create(Arc::clone(&window))
            .expect("create app renderer");
        #[cfg(feature = "accesskit")]
        {
            self.a11y = Some(a11y::A11yBridge::new(
                event_loop,
                &window,
                self.config.title.clone(),
            ));
            window.set_visible(true);
        }
        self.window = Some(window);
        self.backend = Some(backend);
        event_loop.set_control_flow(ControlFlow::Wait);
        if let Some(window) = self.window.as_ref() {
            window.set_ime_allowed(true);
        }
        self.plugins.init_all();
        self.render_now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.plugins.shutdown_all();
            event_loop.exit();
            return;
        }
        if self.plugins.dispatch_window_event(&event) {
            return;
        }
        #[cfg(feature = "accesskit")]
        if let (Some(a11y), Some(window)) = (self.a11y.as_mut(), self.window.as_ref()) {
            a11y.process_event(window, &event);
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.dragging_slider = None;
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                self.dragging_slider = None;
                if let Some(ref w) = self.window {
                    let phys = w.inner_size();
                    self.size = (
                        phys.width as f32 / self.scale_factor as f32,
                        phys.height as f32 / self.scale_factor as f32,
                    );
                    w.request_redraw();
                }
            }
            WindowEvent::Occluded(occ) => {
                self.occluded = occ;
                if !occ {
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                self.astra.set_window_focused(focused);
                if !focused {
                    self.dragging_slider = None;
                }
                if let Some(ref w) = self.window {
                    w.request_redraw();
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
            WindowEvent::CursorLeft { .. } => {
                if self.last_cursor_icon != winit::window::CursorIcon::Default {
                    self.last_cursor_icon = winit::window::CursorIcon::Default;
                    if let Some(ref w) = self.window {
                        w.set_cursor(winit::window::CursorIcon::Default);
                    }
                }
                if self.astra.clear_hover() {
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / self.scale_factor as f32;
                let y = position.y as f32 / self.scale_factor as f32;
                self.cursor = (x, y);
                if let Some((id, rect)) = self.dragging_slider.clone() {
                    let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                    if invoke_slider_handler(&id, frac) {
                        self.render_now();
                    }
                } else {
                    let prev_hover = self.astra.hit_targets.hovered_id();
                    let next_hover = self.astra.pointer_move(x, y);
                    if prev_hover != next_hover {
                        if let Some(ref w) = self.window {
                            w.request_redraw();
                        }
                    }
                    let icon = input::cursor_icon(self.astra.cursor_at(x, y));
                    if icon != self.last_cursor_icon {
                        self.last_cursor_icon = icon;
                        if let Some(ref w) = self.window {
                            w.set_cursor(icon);
                        }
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
                let slider_rect = self.astra.hit_targets.hit_test(x, y).and_then(|t| {
                    t.action
                        .as_deref()
                        .filter(|a| is_slider_action(a))
                        .map(|a| (a.to_string(), t.rect))
                });
                if let Some((id, rect)) = slider_rect {
                    let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                    self.dragging_slider = Some((id.clone(), rect));
                    if invoke_slider_handler(&id, frac) {
                        self.render_now();
                    }
                } else if let Some(action) = self.astra.pointer_click(x, y) {
                    invoke_click_handler(&action);
                    self.render_now();
                } else {
                    // Focus or caret may have moved even though nothing was activated.
                    self.render_now();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                let (x, y) = self.cursor;
                self.dispatch(UiEvent::PointerSecondary { x, y });
            }
            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = KeyMods {
                    primary: if cfg!(target_os = "macos") {
                        self.modifiers.super_key()
                    } else {
                        self.modifiers.control_key()
                    },
                    shift: self.modifiers.shift_key(),
                    alt: self.modifiers.alt_key(),
                };
                if let Some(key) = input::key_name(&event.logical_key, event.text.as_deref(), mods)
                {
                    self.dispatch(UiEvent::KeyDown { key, mods });
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.dispatch(UiEvent::Text(TextInputEvent::ImeCommit(text)));
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) => {
                let preedit = (!text.is_empty()).then_some(text);
                self.dispatch(UiEvent::Text(TextInputEvent::ImePreedit(preedit)));
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let (x, y) = self.cursor;
                let (dx, dy) = input::scroll_delta(delta, self.scale_factor);
                self.dispatch(UiEvent::Scroll {
                    x,
                    y,
                    dx,
                    dy,
                    phase: input::scroll_phase(phase),
                });
            }
            WindowEvent::RedrawRequested if !self.is_idle() => self.render_now(),
            _ => {}
        }
    }
}

/// Launches a native GPU window with default [`AppConfig`] settings and the given title.
///
/// Use [`run_app`] directly when customizing size, theme, fonts, or effect quality.
pub fn run<V: View>(title: impl Into<String>, build: impl FnMut() -> V + 'static) {
    run_app(AppConfig::default().title(title), build);
}

/// Launches a native GPU window running the real [`AstraApp`] pipeline using the default `wgpu` backend.
pub fn run_app<V: View>(config: AppConfig, build: impl FnMut() -> V + 'static) {
    run_app_with_renderer(
        config,
        PluginRegistry::new(),
        Box::new(WgpuRendererFactory),
        build,
    );
}

/// Launches a native GPU window with registered [`AstraPlugin`] lifecycle hooks using the default `wgpu` backend.
pub fn run_app_with_plugins<V: View>(
    config: AppConfig,
    plugins: PluginRegistry,
    build: impl FnMut() -> V + 'static,
) {
    run_app_with_renderer(config, plugins, Box::new(WgpuRendererFactory), build);
}

/// Launches a native GPU window with a caller-supplied [`RendererFactory`] strategy (OCP).
pub fn run_app_with_renderer<V: View>(
    mut config: AppConfig,
    plugins: PluginRegistry,
    renderer_factory: Box<dyn RendererFactory>,
    build: impl FnMut() -> V + 'static,
) {
    let theme = config.theme.clone().unwrap_or_else(|| {
        if config.dark_mode {
            ThemeTokens::dark()
        } else {
            ThemeTokens::light()
        }
    });
    let event_loop = EventLoop::new().expect("create event loop");
    wake::install(event_loop.create_proxy());
    let mut astra = AstraApp::new(theme, StyleSheet::default());
    for (style, bytes, weight) in std::mem::take(&mut config.fonts) {
        astra.text_engine.register_font(style, bytes, weight);
    }
    astra.clipboard = Box::new(clipboard::SystemClipboard::new());
    #[cfg(target_os = "macos")]
    astra.set_scroll_physics(astra_widgets::ScrollPhysics::Bouncing);
    let mut app = ManagedApp {
        modifiers: ModifiersState::empty(),
        config,
        build,
        astra,
        window: None,
        renderer_factory: Some(renderer_factory),
        backend: None,
        size: (720.0, 480.0),
        scale_factor: 2.0,
        cursor: (0.0, 0.0),
        last_cursor_icon: winit::window::CursorIcon::Default,
        dragging_slider: None,
        occluded: false,
        plugins,
        started: std::time::Instant::now(),
        animating: false,
        last_ime_rect: None,
        automation: automation_bridge::AutomationState::from_env(),
        #[cfg(feature = "accesskit")]
        a11y: None,
    };
    event_loop.run_app(&mut app).expect("run event loop");
}

/// Compiles the workspace guides as doctests so their code blocks cannot rot.
///
/// `astra-app` is the only crate that can see the whole public surface the guides
/// use (`astra::prelude::*` plus `run_app`), so the guides are attached here.
/// `cargo test --doc -p astra-app` fails if any guide example stops compiling.
#[doc = include_str!("../../../README.md")]
#[doc = include_str!("../../../docs/GETTING_STARTED.md")]
#[doc = include_str!("../../../docs/COOKBOOK.md")]
#[cfg(doc)]
mod _guide_doctests {}
