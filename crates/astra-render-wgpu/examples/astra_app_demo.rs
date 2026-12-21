//! Live `wgpu` window driven 100% by `AstraApp` (`col!`, `row!`, `text`, `button`, `switch`,
//! `checkbox`, `slider`, `progress_bar`, `pointer_move`, `pointer_click`, `display_list`).
//!
//! Run with: `cargo run -p astra-render-wgpu --example astra_app_demo`

use astra::prelude::*;
use astra_render::RenderBackend;
use astra_render_wgpu::WgpuBackend;
use astra_text::FontStyle;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, Modifiers, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

struct DemoState {
    count: i32,
    dark: bool,
    live_preview: bool,
    reduced_motion: bool,
    slider_value: f32,
    dragging_slider: bool,
    status: &'static str,
}

struct DemoHost {
    window: Option<Arc<Window>>,
    backend: Option<WgpuBackend>,
    app: AstraApp,
    state: DemoState,
    size: (f32, f32),
    scale: f64,
    cursor: (f32, f32),
    modifiers: Modifiers,
    needs_remount: bool,
}

impl DemoHost {
    fn new() -> Self {
        Self {
            window: None,
            backend: None,
            app: AstraApp::new(ThemeTokens::dark(), StyleSheet::default()),
            state: DemoState {
                count: 0,
                dark: true,
                live_preview: true,
                reduced_motion: false,
                slider_value: 0.65,
                dragging_slider: false,
                status: "Ready",
            },
            size: (760.0, 520.0),
            scale: 2.0,
            cursor: (0.0, 0.0),
            modifiers: Modifiers::default(),
            needs_remount: true,
        }
    }

    fn build_view(&self) -> impl View {
        let mode_label = if self.state.dark { "Switch to Light" } else { "Switch to Dark" };
        let pct = (self.state.slider_value * 100.0).round() as u32;
        col![16.0;
            text("Astra UI — Core Spine Demo").font_size(26.0).font_weight("Bold"),
            text(format!("Count: {}  ·  Value: {pct}%  ·  {}", self.state.count, self.state.status)).font_size(15.0),
            row![12.0;
                button("-1").style(ButtonStyle::Secondary).on_click_id("dec"),
                button("+1").style(ButtonStyle::Primary).on_click_id("inc"),
                button("Reset").style(ButtonStyle::Destructive).on_click_id("reset"),
                button(mode_label).style(ButtonStyle::Ghost).on_click_id("toggle_theme"),
            ],
            astra::widgets::TextField { placeholder: "Click & type here (⌘A, ⌘Z, ⇧←/→)...".into() },
            switch("Enable live preview", self.state.live_preview).on_click_id("toggle_preview"),
            checkbox("Reduced motion", self.state.reduced_motion).on_click_id("toggle_motion"),
            slider(self.state.slider_value, 0.0, 1.0).on_click_id("slider"),
            progress_bar(self.state.slider_value),
        ]
        .padding(28.0)
        .width_fill()
    }

    fn update_slider_from_x(&mut self, x: f32) {
        if let Some(target) = self.app.hit_targets.target_by_action("slider") {
            let pad = 8.0;
            let track_w = (target.rect.width - pad * 2.0).max(1.0);
            let next = ((x - (target.rect.x + pad)) / track_w).clamp(0.0, 1.0);
            if (next - self.state.slider_value).abs() > 0.001 {
                self.state.slider_value = next;
                self.state.status = "Adjusted slider";
                self.needs_remount = true;
            }
        }
    }

    fn handle_action(&mut self, action: &str) {
        match action {
            "inc" => {
                self.state.count += 1;
                self.state.status = "Incremented";
            }
            "dec" => {
                self.state.count -= 1;
                self.state.status = "Decremented";
            }
            "reset" => {
                self.state.count = 0;
                self.state.slider_value = 0.5;
                self.state.status = "Reset";
            }
            "toggle_preview" => {
                self.state.live_preview = !self.state.live_preview;
                self.state.status = if self.state.live_preview { "Preview ON" } else { "Preview OFF" };
            }
            "toggle_motion" => {
                self.state.reduced_motion = !self.state.reduced_motion;
                self.state.status = if self.state.reduced_motion { "Reduced motion ON" } else { "Reduced motion OFF" };
            }
            "slider" => {
                self.state.dragging_slider = true;
                self.update_slider_from_x(self.cursor.0);
                return;
            }
            "toggle_theme" => {
                self.state.dark = !self.state.dark;
                self.app.theme = if self.state.dark {
                    ThemeTokens::dark()
                } else {
                    ThemeTokens::light()
                };
                self.state.status = if self.state.dark { "Dark theme" } else { "Light theme" };
            }
            _ => return,
        }
        self.needs_remount = true;
    }

    fn render(&mut self) {
        let constraints = Constraints { max_width: self.size.0, max_height: self.size.1 };
        if self.needs_remount {
            self.app.reconcile_and_render(self.build_view(), constraints);
            self.needs_remount = false;
        } else {
            self.app.render_frame(1, constraints);
        }
        let bg = self.app.theme.background;
        if let Some(ref mut backend) = self.backend {
            backend.set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);
            backend.begin_frame();
            backend.submit_backdrop_styled(
                self.app.display_list(),
                self.size.0,
                self.size.1,
                FontStyle::Sans,
            );
            backend.present();
        }
    }
}

impl ApplicationHandler for DemoHost {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Astra UI — Core Spine Demo")
            .with_inner_size(LogicalSize::new(760.0, 520.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        window.set_ime_allowed(true);
        self.scale = window.scale_factor();
        let phys = window.inner_size();
        self.size = (phys.width as f32 / self.scale as f32, phys.height as f32 / self.scale as f32);
        let backend = WgpuBackend::new(Arc::clone(&window)).expect("create wgpu backend");
        self.window = Some(window);
        self.backend = Some(backend);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m,
            WindowEvent::Ime(ime) => {
                let changed = match ime {
                    Ime::Preedit(s, _) => self.app.handle_text_event(TextInputEvent::ImePreedit((!s.is_empty()).then_some(s))),
                    Ime::Commit(s) => self.app.handle_text_event(TextInputEvent::ImeCommit(s)),
                    Ime::Enabled | Ime::Disabled => false,
                };
                if changed {
                    if let Some(ref w) = self.window { w.request_redraw(); }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = self.modifiers.state();
                let cmd = mods.super_key() || mods.control_key();
                let shift = mods.shift_key();
                let ev = match &event.logical_key {
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("a") => Some(TextInputEvent::SelectAll),
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("z") && shift => Some(TextInputEvent::Redo),
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("z") => Some(TextInputEvent::Undo),
                    Key::Named(NamedKey::Backspace) => Some(TextInputEvent::Backspace),
                    Key::Named(NamedKey::Delete) => Some(TextInputEvent::DeleteForward),
                    Key::Named(NamedKey::ArrowLeft) => Some(TextInputEvent::MoveLeft { extend: shift }),
                    Key::Named(NamedKey::ArrowRight) => Some(TextInputEvent::MoveRight { extend: shift }),
                    Key::Named(NamedKey::Space) => Some(TextInputEvent::Insert(" ".into())),
                    Key::Character(s) if !cmd => Some(TextInputEvent::Insert(s.to_string())),
                    _ => None,
                };
                if let Some(text_ev) = ev {
                    if self.app.handle_text_event(text_ev) {
                        if let Some(ref w) = self.window { w.request_redraw(); }
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(ref mut b) = self.backend {
                    b.on_resize(sz.width, sz.height);
                }
                self.size = (sz.width as f32 / self.scale as f32, sz.height as f32 / self.scale as f32);
                self.needs_remount = true;
                if let Some(ref w) = self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32 / self.scale as f32, position.y as f32 / self.scale as f32);
                if self.state.dragging_slider {
                    self.update_slider_from_x(self.cursor.0);
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                    return;
                }
                let prev = self.app.hit_targets.hovered_id();
                let next = self.app.pointer_move(self.cursor.0, self.cursor.1);
                if prev != next {
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                self.state.dragging_slider = false;
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(action) = self.app.pointer_click(self.cursor.0, self.cursor.1) {
                    self.handle_action(&action);
                }
                if let Some(ref w) = self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    let mut host = DemoHost::new();
    event_loop.run_app(&mut host).expect("run loop");
}
