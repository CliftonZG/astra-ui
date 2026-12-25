//! Live `wgpu` window driven 100% by `AstraApp` (`col!`, `row!`, `text`, `button`, `switch`,
//! `checkbox`, `slider`, `progress_bar`, `pointer_move`, `pointer_click`, `display_list`).
//!
//! Run with: `cargo run -p astra-render-wgpu --example astra_app_demo`

mod common;

use astra::prelude::*;
use astra::text_input::TextInputEvent;
use astra_render::{
    ColorRgba, DisplayList, DrawCommand, Rect, RenderBackend, TextAlign, TextWeightStyle,
};
use astra_render_wgpu::WgpuBackend;
use astra_text::FontStyle;
use common::{FpsWindow, ResourceMonitor};
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};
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
    backdrop_valid: bool,
    fps: FpsWindow,
    res: ResourceMonitor,
    last_cpu_ms: f32,
    last_frame_ms: f32,
    last_log: Instant,
    log_file: Option<std::fs::File>,
}

impl DemoHost {
    fn new() -> Self {
        let log_file = std::env::var("ASTRA_PERF_LOG").ok().and_then(|path| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .ok()
        });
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
            size: (760.0, 560.0),
            scale: 2.0,
            cursor: (0.0, 0.0),
            modifiers: Modifiers::default(),
            needs_remount: true,
            backdrop_valid: false,
            fps: FpsWindow::new(),
            res: ResourceMonitor::spawn(),
            last_cpu_ms: 0.0,
            last_frame_ms: 0.0,
            last_log: Instant::now() - Duration::from_secs(1),
            log_file,
        }
    }

    fn build_view(&self) -> impl View {
        let mode_label = if self.state.dark {
            "Switch to Light"
        } else {
            "Switch to Dark"
        };
        let pct = (self.state.slider_value * 100.0).round() as u32;
        col![16.0;
            text("Astra UI — Core Spine Demo").font_size(26.0).bold(),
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
                self.state.status = if self.state.live_preview {
                    "Preview ON"
                } else {
                    "Preview OFF"
                };
            }
            "toggle_motion" => {
                self.state.reduced_motion = !self.state.reduced_motion;
                self.state.status = if self.state.reduced_motion {
                    "Reduced motion ON"
                } else {
                    "Reduced motion OFF"
                };
            }
            "slider" => {
                self.state.dragging_slider = true;
                self.update_slider_from_x(self.cursor.0);
                return;
            }
            "toggle_theme" => {
                self.state.dark = !self.state.dark;
                let theme = if self.state.dark {
                    ThemeTokens::dark()
                } else {
                    ThemeTokens::light()
                };
                self.app.set_theme(theme);
                self.state.status = if self.state.dark {
                    "Dark theme"
                } else {
                    "Light theme"
                };
                self.backdrop_valid = false;
            }
            _ => return,
        }
        self.needs_remount = true;
    }

    fn render(&mut self) {
        let t0 = Instant::now();
        self.fps.record_frame(t0);
        let (fps_min, fps_max, fps_avg, fps_med) = self.fps.summary();
        let footer_h = 44.0;
        let constraints = Constraints {
            max_width: self.size.0,
            max_height: (self.size.1 - footer_h).max(120.0),
        };
        let profile = if self.needs_remount {
            self.needs_remount = false;
            self.app
                .reconcile_and_render(self.build_view(), constraints)
        } else {
            self.app.render_frame(1, constraints)
        };
        let rec = self.app.last_reconcile_stats();
        let bg = self.app.theme.background;
        let surf = self.app.theme.surface;
        let text_hi = self.app.theme.foreground;
        let border = ColorRgba {
            r: text_hi.r,
            g: text_hi.g,
            b: text_hi.b,
            a: 0.16,
        };
        let rss_mb = self.res.rss_mb();
        let cpu_pct = self.res.cpu_pct();

        if let Some(ref mut backend) = self.backend {
            let st = &backend.stats;
            let full_renders = st.full_backdrop_renders;
            let dmg_hits = st.backdrop_cache_hits;
            let dmg_pct = if st.total_pixels > 0 {
                st.damage_pixels as f32 / st.total_pixels as f32 * 100.0
            } else {
                0.0
            };

            let (w, h) = self.size;
            let fy = (h - footer_h).max(0.0);
            let hud_rect = Rect::new(0.0, fy, w, footer_h);
            let mut combined_dl = self.app.display_list().clone();
            combined_dl.push(DrawCommand::FillRect {
                rect: hud_rect,
                color: ColorRgba {
                    r: surf.r,
                    g: surf.g,
                    b: surf.b,
                    a: 1.0,
                },
            });
            combined_dl.push(DrawCommand::Hairline {
                x0: 0.0,
                y0: fy + 0.5,
                x1: w,
                y1: fy + 0.5,
                color: border,
            });
            let line1 = format!(
                "RSS {rss_mb:.0}MB · CPU {cpu_pct:.0}% · Work {:.2}ms / Frame {:.1}ms · FPS avg {fps_avg:.0} med {fps_med:.0} min {fps_min:.0} max {fps_max:.0}",
                self.last_cpu_ms,
                self.last_frame_ms,
            );
            let line2 = format!(
                "Full {full_renders} · DmgHits {dmg_hits} ({dmg_pct:.1}%) · Paint {} / Reused {} · Patch {} / Remount {}",
                profile.nodes_repainted,
                profile.nodes_reused,
                rec.patched,
                u8::from(rec.remounted),
            );
            let hud_color = ColorRgba {
                r: text_hi.r,
                g: text_hi.g,
                b: text_hi.b,
                a: 0.9,
            };
            combined_dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(14.0, fy + 4.0, (w - 28.0).max(120.0), 18.0),
                text: line1,
                font_size: 10.5,
                style: TextWeightStyle::SansMedium,
                align: TextAlign::Start,
                color: hud_color,
            });
            combined_dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(14.0, fy + 22.0, (w - 28.0).max(120.0), 18.0),
                text: line2,
                font_size: 10.5,
                style: TextWeightStyle::SansMedium,
                align: TextAlign::Start,
                color: hud_color,
            });

            let is_full = !self.backdrop_valid || rec.remounted;
            backend.set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);
            if is_full {
                backend.begin_frame();
                backend.submit_backdrop_styled(&DisplayList::new(), w, h, FontStyle::Sans);
            } else {
                backend.begin_overlay();
            }
            backend.submit_overlay_styled(&combined_dl, w, h, FontStyle::Sans);
            self.last_cpu_ms = t0.elapsed().as_secs_f32() * 1000.0;
            if is_full {
                backend.present();
                self.backdrop_valid = true;
            } else {
                let mut damage = vec![hud_rect];
                if let Some(d) = self.app.last_damage_rect() {
                    let pad = 6.0;
                    damage.push(Rect::new(
                        (d.x - pad).max(0.0),
                        (d.y - pad).max(0.0),
                        (d.width + pad * 2.0).min(w),
                        (d.height + pad * 2.0).min(h),
                    ));
                }
                backend.present_overlay_partial(&damage);
            }
            self.last_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;

            if t0.duration_since(self.last_log) >= Duration::from_millis(500) {
                self.last_log = t0;
                let line = format!(
                    "rss_mb={rss_mb:.1} cpu_pct={cpu_pct:.1} work_ms={:.2} frame_ms={:.2} fps_avg={fps_avg:.1} fps_med={fps_med:.1} fps_min={fps_min:.1} fps_max={fps_max:.1} full={full_renders} dmg_hits={dmg_hits} dmg_pct={dmg_pct:.1} paint={} reused={} patch={} remount={}\n",
                    self.last_cpu_ms,
                    self.last_frame_ms,
                    profile.nodes_repainted,
                    profile.nodes_reused,
                    rec.patched,
                    u8::from(rec.remounted),
                );
                if let Some(ref mut f) = self.log_file {
                    let _ = f.write_all(line.as_bytes());
                    let _ = f.flush();
                }
            }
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
            .with_inner_size(LogicalSize::new(760.0, 560.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        window.set_ime_allowed(true);
        self.scale = window.scale_factor();
        let phys = window.inner_size();
        self.size = (
            phys.width as f32 / self.scale as f32,
            phys.height as f32 / self.scale as f32,
        );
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
                    Ime::Preedit(s, _) => self.app.handle_text_event(TextInputEvent::ImePreedit(
                        (!s.is_empty()).then_some(s),
                    )),
                    Ime::Commit(s) => self.app.handle_text_event(TextInputEvent::ImeCommit(s)),
                    Ime::Enabled | Ime::Disabled => false,
                };
                if changed {
                    if let Some(ref w) = self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = self.modifiers.state();
                let cmd = mods.super_key() || mods.control_key();
                let shift = mods.shift_key();
                let ev = match &event.logical_key {
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("a") => {
                        Some(TextInputEvent::SelectAll)
                    }
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("z") && shift => {
                        Some(TextInputEvent::Redo)
                    }
                    Key::Character(s) if cmd && s.eq_ignore_ascii_case("z") => {
                        Some(TextInputEvent::Undo)
                    }
                    Key::Named(NamedKey::Backspace) => Some(TextInputEvent::Backspace),
                    Key::Named(NamedKey::Delete) => Some(TextInputEvent::DeleteForward),
                    Key::Named(NamedKey::ArrowLeft) => {
                        Some(TextInputEvent::MoveLeft { extend: shift })
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        Some(TextInputEvent::MoveRight { extend: shift })
                    }
                    Key::Named(NamedKey::Space) => Some(TextInputEvent::Insert(" ".into())),
                    Key::Character(s) if !cmd => Some(TextInputEvent::Insert(s.to_string())),
                    _ => None,
                };
                if let Some(text_ev) = ev {
                    if self.app.handle_text_event(text_ev) {
                        if let Some(ref w) = self.window {
                            w.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::Resized(sz) => {
                if let Some(ref mut b) = self.backend {
                    b.on_resize(sz.width, sz.height);
                }
                self.size = (
                    sz.width as f32 / self.scale as f32,
                    sz.height as f32 / self.scale as f32,
                );
                self.needs_remount = true;
                self.backdrop_valid = false;
                if let Some(ref w) = self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (
                    position.x as f32 / self.scale as f32,
                    position.y as f32 / self.scale as f32,
                );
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
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.state.dragging_slider = false;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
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
