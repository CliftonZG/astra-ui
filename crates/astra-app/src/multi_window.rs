//! Real multi-window `winit` host driving independent [`AstraApp`] + [`WgpuBackend`] windows
//! tracked by [`WindowManager`].

use crate::plugin::PluginRegistry;
use crate::windows::WindowManager;
use crate::AppConfig;
use astra::AstraApp;
use astra_render::{Rect, RenderBackend};
use astra_render_wgpu::WgpuBackend;
use astra_style_layout::{Constraints, StyleSheet, ThemeTokens};
use astra_text::FontStyle;
use astra_widgets::{
    clear_window_click_handlers, invoke_click_handler, invoke_slider_handler, is_slider_action,
    set_active_callback_window, View, ViewNode,
};
use std::collections::HashMap;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

type BoxedBuilder = Box<dyn FnMut(&mut u64) -> ViewNode + 'static>;

struct BuiltNode(ViewNode);

impl View for BuiltNode {
    fn into_node(self, _next_id: &mut u64) -> ViewNode {
        self.0
    }
}

struct PendingWindow {
    label: String,
    config: AppConfig,
    build: BoxedBuilder,
}

struct LiveWindow {
    label: String,
    config: AppConfig,
    build: BoxedBuilder,
    astra: AstraApp,
    window: Arc<Window>,
    backend: WgpuBackend,
    size: (f32, f32),
    scale_factor: f64,
    cursor: (f32, f32),
    last_cursor_icon: winit::window::CursorIcon,
    dragging_slider: Option<(String, Rect)>,
    occluded: bool,
}

impl LiveWindow {
    fn is_idle(&self) -> bool {
        self.occluded
            || self.size.0 <= 0.0
            || self.size.1 <= 0.0
            || self.window.is_minimized().unwrap_or(false)
    }

    fn render_now(&mut self) {
        if self.is_idle() {
            return;
        }
        let (w, h) = self.size;
        let bg = self.astra.theme.background;
        self.backend
            .set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);
        self.backend.set_effect_quality(self.config.effect_quality);

        set_active_callback_window(&self.label);
        clear_window_click_handlers(&self.label);
        let mut next_id = 1u64;
        let root_node = (self.build)(&mut next_id);
        let bounds = Constraints {
            max_width: w,
            max_height: h,
        };
        let _ = self.astra.mount_and_render(BuiltNode(root_node), bounds);

        let dl = self.astra.display_list().clone();
        self.backend.begin_backdrop();
        self.backend.begin_overlay();
        self.backend.swap_text_engine(&mut self.astra.text_engine);
        self.backend
            .submit_backdrop_styled(&dl, w, h, FontStyle::Sans);
        self.backend.present_full_backdrop();
        self.backend.swap_text_engine(&mut self.astra.text_engine);
    }
}

struct MultiWindowRunner {
    pending: Vec<PendingWindow>,
    live: HashMap<WindowId, LiveWindow>,
    labels: HashMap<WindowId, String>,
    manager: WindowManager,
    plugins: PluginRegistry,
}

impl MultiWindowRunner {
    fn spawn_pending(&mut self, event_loop: &ActiveEventLoop) {
        let pending = std::mem::take(&mut self.pending);
        for spec in pending {
            if !self
                .manager
                .register(spec.label.clone(), spec.config.clone())
            {
                continue;
            }
            let win_spec = crate::host::HostedWindowSpec::desktop(
                &spec.config.title,
                spec.config.width as f64,
                spec.config.height as f64,
            )
            .with_unified_titlebar(false)
            .with_vibrancy(false);
            let window = crate::host::create_hosted_window(event_loop, win_spec)
                .expect("create window");
            let id = window.id();
            let scale_factor = window.scale_factor();
            let phys = window.inner_size();
            let size = (
                phys.width as f32 / scale_factor as f32,
                phys.height as f32 / scale_factor as f32,
            );
            let backend = WgpuBackend::new(Arc::clone(&window)).expect("create wgpu backend");
            let theme = if spec.config.dark_mode {
                ThemeTokens::dark()
            } else {
                ThemeTokens::light()
            };
            #[cfg(target_os = "macos")]
            let mut astra = AstraApp::new(theme, StyleSheet::default());
            #[cfg(target_os = "macos")]
            astra.set_scroll_physics(astra_widgets::ScrollPhysics::Bouncing);
            #[cfg(not(target_os = "macos"))]
            let astra = AstraApp::new(theme, StyleSheet::default());
            let mut live_win = LiveWindow {
                label: spec.label.clone(),
                config: spec.config,
                build: spec.build,
                astra,
                window,
                backend,
                size,
                scale_factor,
                cursor: (0.0, 0.0),
                last_cursor_icon: winit::window::CursorIcon::Default,
                dragging_slider: None,
                occluded: false,
            };
            live_win.render_now();
            self.labels.insert(id, spec.label);
            self.live.insert(id, live_win);
        }
    }

    fn close_window(&mut self, event_loop: &ActiveEventLoop, id: WindowId) {
        if let Some(label) = self.labels.remove(&id) {
            clear_window_click_handlers(&label);
            self.manager.close(&label);
        }
        self.live.remove(&id);
        if self.live.is_empty() {
            self.plugins.shutdown_all();
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for MultiWindowRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.live.is_empty() {
            return;
        }
        self.spawn_pending(event_loop);
        event_loop.set_control_flow(ControlFlow::Wait);
        self.plugins.init_all();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.close_window(event_loop, id);
            return;
        }
        if self.plugins.dispatch_window_event(&event) {
            return;
        }
        let Some(win) = self.live.get_mut(&id) else {
            return;
        };
        match event {
            WindowEvent::Focused(true) => {
                self.manager.set_focused(&win.label);
                win.astra.set_window_focused(true);
                win.window.request_redraw();
            }
            WindowEvent::Focused(false) => {
                win.dragging_slider = None;
                win.astra.set_window_focused(false);
                win.window.request_redraw();
            }
            WindowEvent::Occluded(occ) => {
                win.occluded = occ;
                self.manager.set_visible(&win.label, !occ);
                if !occ {
                    win.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                win.scale_factor = scale_factor;
                win.dragging_slider = None;
                let phys = win.window.inner_size();
                win.size = (
                    phys.width as f32 / win.scale_factor as f32,
                    phys.height as f32 / win.scale_factor as f32,
                );
                win.window.request_redraw();
            }
            WindowEvent::Resized(sz) => {
                if sz.width == 0 || sz.height == 0 {
                    win.size = (0.0, 0.0);
                    return;
                }
                win.backend.on_resize(sz.width, sz.height);
                win.size = (
                    sz.width as f32 / win.scale_factor as f32,
                    sz.height as f32 / win.scale_factor as f32,
                );
                win.render_now();
            }
            WindowEvent::CursorLeft { .. } => {
                if win.last_cursor_icon != winit::window::CursorIcon::Default {
                    win.last_cursor_icon = winit::window::CursorIcon::Default;
                    win.window.set_cursor(winit::window::CursorIcon::Default);
                }
                if win.astra.clear_hover() {
                    win.window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / win.scale_factor as f32;
                let y = position.y as f32 / win.scale_factor as f32;
                win.cursor = (x, y);
                if let Some((sid, rect)) = win.dragging_slider.clone() {
                    let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                    set_active_callback_window(&win.label);
                    if invoke_slider_handler(&sid, frac) {
                        win.render_now();
                    }
                } else {
                    win.astra.pointer_move(x, y);
                    let icon = crate::input::cursor_icon(win.astra.cursor_at(x, y));
                    if icon != win.last_cursor_icon {
                        win.last_cursor_icon = icon;
                        win.window.set_cursor(icon);
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                win.dragging_slider = None;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = win.cursor;
                set_active_callback_window(&win.label);
                let slider_rect = win.astra.hit_targets.hit_test(x, y).and_then(|t| {
                    t.action
                        .as_deref()
                        .filter(|a| is_slider_action(a))
                        .map(|a| (a.to_string(), t.rect))
                });
                if let Some((sid, rect)) = slider_rect {
                    let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0);
                    win.dragging_slider = Some((sid.clone(), rect));
                    if invoke_slider_handler(&sid, frac) {
                        win.render_now();
                    }
                } else if let Some(action) = win.astra.pointer_click(x, y) {
                    if invoke_click_handler(&action) {
                        win.render_now();
                    }
                }
            }
            WindowEvent::RedrawRequested if !win.is_idle() => win.render_now(),
            _ => {}
        }
    }
}

/// Builder for launching multiple named native GPU windows tracked by [`WindowManager`].
#[derive(Default)]
pub struct MultiWindowApp {
    pending: Vec<PendingWindow>,
    plugins: PluginRegistry,
}

impl MultiWindowApp {
    /// Creates an empty multi-window application builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a named window to be spawned when the event loop resumes.
    #[must_use]
    pub fn window<V: View>(
        mut self,
        label: impl Into<String>,
        config: AppConfig,
        mut build: impl FnMut() -> V + 'static,
    ) -> Self {
        self.pending.push(PendingWindow {
            label: label.into(),
            config,
            build: Box::new(move |next_id| build().into_node(next_id)),
        });
        self
    }

    /// Attaches a [`PluginRegistry`] whose lifecycle hooks run across all windows.
    #[must_use]
    pub fn with_plugins(mut self, plugins: PluginRegistry) -> Self {
        self.plugins = plugins;
        self
    }

    /// Starts the `winit` event loop, spawning all registered windows and exiting once the
    /// final window is closed.
    pub fn run(self) {
        let event_loop = EventLoop::new().expect("create event loop");
        let mut runner = MultiWindowRunner {
            pending: self.pending,
            live: HashMap::new(),
            labels: HashMap::new(),
            manager: WindowManager::new(),
            plugins: self.plugins,
        };
        event_loop.run_app(&mut runner).expect("run event loop");
    }
}
