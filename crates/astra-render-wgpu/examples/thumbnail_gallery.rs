//! Virtualized 5,000-thumbnail GPU stress test (Column/Grid ↔ Row) using `ImagePipeline`,
//! `GridTemplate::auto_fit`, bounded LRU GPU VRAM eviction, and hardware scissor clipping.
//!
//! Run with: `cargo run --release -p astra-render-wgpu --example thumbnail_gallery`

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, RenderBackend, TextAlign, TextWeightStyle};
use astra_render_wgpu::WgpuBackend;
use astra_style_layout::{GridTemplate, LayoutRect};
use astra_text::FontStyle;
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const TOTAL_ITEMS: usize = 5_000;
const TEX_W: u32 = 256;
const TEX_H: u32 = 160;
const TEX_BYTES: usize = (TEX_W * TEX_H * 4) as usize;
const MAX_GPU_TEXTURES: usize = 128;
const HEADER_H: f32 = 52.0;
const PAD: f32 = 16.0;
const GAP: f32 = 14.0;
const CARD_CAPTION_H: f32 = 28.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutMode {
    Grid,
    Row,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollAxis {
    Horizontal,
    Vertical,
}

struct LruTextureCache {
    tick: u64,
    last_used: HashMap<u64, u64>,
    order: VecDeque<u64>,
}

impl LruTextureCache {
    fn new() -> Self {
        Self { tick: 0, last_used: HashMap::new(), order: VecDeque::new() }
    }

    fn ensure_uploaded(&mut self, backend: &mut WgpuBackend, id: u64) {
        self.tick += 1;
        if self.last_used.contains_key(&id) {
            self.last_used.insert(id, self.tick);
            return;
        }
        let rgba = generate_thumbnail(id, TEX_W, TEX_H);
        let mut recycled = None;
        while self.last_used.len() >= MAX_GPU_TEXTURES {
            let Some(oldest_id) = self.order.pop_front() else { break };
            if self.last_used.remove(&oldest_id).is_some() {
                if recycled.is_none() {
                    recycled = Some(oldest_id);
                } else {
                    backend.remove_image(oldest_id);
                }
            }
        }
        if let Some(old_id) = recycled {
            backend.recycle_image(old_id, id, TEX_W, TEX_H, &rgba);
        } else {
            backend.upload_image(id, TEX_W, TEX_H, &rgba);
        }
        self.last_used.insert(id, self.tick);
        self.order.push_back(id);
    }

    fn len(&self) -> usize {
        self.last_used.len()
    }
}

fn generate_thumbnail(id: u64, w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hue = ((id.wrapping_mul(137)) % 360) as f32;
    let (r1, g1, b1) = hsl_to_rgb(hue, 0.68, 0.42);
    let (r2, g2, b2) = hsl_to_rgb((hue + 55.0) % 360.0, 0.72, 0.24);
    let stripe_freq = 12 + (id % 20) as u32;
    for y in 0..h {
        let vy = y as f32 / h as f32;
        for x in 0..w {
            let vx = x as f32 / w as f32;
            let t = (vx * 0.6 + vy * 0.4).clamp(0.0, 1.0);
            let wave = if ((x + y) / stripe_freq).is_multiple_of(2) { 1.08 } else { 0.94 };
            let circle_dx = vx - (0.3 + (id % 5) as f32 * 0.1);
            let circle_dy = vy - (0.35 + (id % 3) as f32 * 0.15);
            let glow = (1.0 - (circle_dx * circle_dx + circle_dy * circle_dy).sqrt() * 2.4).max(0.0);
            let idx = ((y * w + x) * 4) as usize;
            buf[idx] = ((r1 * (1.0 - t) + r2 * t) * wave * 255.0 + glow * 70.0).clamp(0.0, 255.0) as u8;
            buf[idx + 1] = ((g1 * (1.0 - t) + g2 * t) * wave * 255.0 + glow * 70.0).clamp(0.0, 255.0) as u8;
            buf[idx + 2] = ((b1 * (1.0 - t) + b2 * t) * wave * 255.0 + glow * 90.0).clamp(0.0, 255.0) as u8;
            buf[idx + 3] = 255;
        }
    }
    buf
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = match (h as u32) / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (r + m, g + m, b + m)
}

struct FpsWindow {
    samples: VecDeque<f32>,
    last_frame: Option<Instant>,
}

impl FpsWindow {
    fn new() -> Self {
        Self { samples: VecDeque::with_capacity(120), last_frame: None }
    }

    fn record_frame(&mut self, now: Instant) {
        if let Some(prev) = self.last_frame {
            let dt = now.duration_since(prev).as_secs_f32();
            if dt > 0.0005 && dt < 0.25 {
                if self.samples.len() >= 120 {
                    self.samples.pop_front();
                }
                self.samples.push_back(1.0 / dt);
            }
        }
        self.last_frame = Some(now);
    }

    /// Returns `(min, max, avg, median)` FPS over the rolling active-scroll window.
    fn summary(&self) -> (f32, f32, f32, f32) {
        if self.samples.is_empty() {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let mut sorted: Vec<f32> = self.samples.iter().copied().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let min = sorted[0];
        let max = sorted[sorted.len() - 1];
        let avg = sorted.iter().sum::<f32>() / sorted.len() as f32;
        let mid = sorted.len() / 2;
        let median = if sorted.len().is_multiple_of(2) {
            (sorted[mid - 1] + sorted[mid]) * 0.5
        } else {
            sorted[mid]
        };
        (min, max, avg, median)
    }
}

/// Background resource monitor (samples RSS KB and CPU% off the UI thread every 1s).
struct ResourceMonitor {
    rss_kb: Arc<AtomicU64>,
    cpu_tenths: Arc<AtomicU64>,
}

impl ResourceMonitor {
    fn spawn() -> Self {
        let rss_kb = Arc::new(AtomicU64::new(0));
        let cpu_tenths = Arc::new(AtomicU64::new(0));
        let rss_tx = Arc::clone(&rss_kb);
        let cpu_tx = Arc::clone(&cpu_tenths);
        let pid = std::process::id().to_string();
        let _ = std::thread::Builder::new()
            .name("astra-perf-monitor".into())
            .spawn(move || loop {
                if let Ok(out) = std::process::Command::new("ps")
                    .args(["-o", "rss=,pcpu=", "-p", &pid])
                    .output()
                {
                    if let Ok(text) = std::str::from_utf8(&out.stdout) {
                        let mut parts = text.split_whitespace();
                        if let Some(rss) = parts.next().and_then(|s| s.parse::<u64>().ok()) {
                            rss_tx.store(rss, Ordering::Relaxed);
                        }
                        if let Some(cpu) = parts.next().and_then(|s| s.parse::<f64>().ok()) {
                            cpu_tx.store((cpu * 10.0).round().max(0.0) as u64, Ordering::Relaxed);
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(1));
            });
        Self { rss_kb, cpu_tenths }
    }

    fn rss_mb(&self) -> f32 {
        self.rss_kb.load(Ordering::Relaxed) as f32 / 1024.0
    }

    fn cpu_pct(&self) -> f32 {
        self.cpu_tenths.load(Ordering::Relaxed) as f32 / 10.0
    }
}

struct GalleryApp {
    window: Option<Arc<Window>>,
    backend: Option<WgpuBackend>,
    cache: LruTextureCache,
    fps: FpsWindow,
    res: ResourceMonitor,
    mode: LayoutMode,
    size: (f32, f32),
    scale: f64,
    scroll: f32,
    scroll_axis: Option<ScrollAxis>,
    cursor: (f32, f32),
    toggle_rect: Rect,
    last_frame_ms: f32,
    last_cpu_ms: f32,
    last_log: Instant,
    log_file: Option<std::fs::File>,
}

impl GalleryApp {
    fn new() -> Self {
        let log_path = std::env::var("ASTRA_PERF_LOG")
            .unwrap_or_else(|_| "thumbnail_gallery_perf.log".into());
        let log_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok();
        println!("perf_log={log_path}");
        Self {
            window: None,
            backend: None,
            cache: LruTextureCache::new(),
            fps: FpsWindow::new(),
            res: ResourceMonitor::spawn(),
            mode: LayoutMode::Grid,
            size: (1180.0, 760.0),
            scale: 2.0,
            scroll: 0.0,
            scroll_axis: None,
            cursor: (0.0, 0.0),
            toggle_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            last_frame_ms: 0.0,
            last_cpu_ms: 0.0,
            last_log: Instant::now() - Duration::from_secs(1),
            log_file,
        }
    }

    fn max_scroll(&self) -> f32 {
        let vp_w = (self.size.0 - PAD * 2.0).max(200.0);
        let vp_h = (self.size.1 - HEADER_H - PAD * 2.0).max(200.0);
        match self.mode {
            LayoutMode::Grid => {
                let grid = GridTemplate::auto_fit(vp_w, 220.0, GAP, GAP, 178.0);
                (grid.content_height(vp_w, TOTAL_ITEMS) - vp_h).max(0.0)
            }
            LayoutMode::Row => {
                let card_w = 260.0;
                (TOTAL_ITEMS as f32 * (card_w + GAP) - GAP - vp_w).max(0.0)
            }
        }
    }

    fn render(&mut self) {
        let t0 = Instant::now();
        self.fps.record_frame(t0);
        let (fps_min, fps_max, fps_avg, fps_med) = self.fps.summary();
        let (w, h) = self.size;
        let max_s = self.max_scroll();
        self.scroll = self.scroll.clamp(0.0, max_s);
        let Some(ref mut backend) = self.backend else { return };

        let bg = ColorRgba { r: 0.075, g: 0.082, b: 0.102, a: 1.0 };
        let card_bg = ColorRgba { r: 0.125, g: 0.135, b: 0.165, a: 1.0 };
        let header_bg = ColorRgba { r: 0.10, g: 0.11, b: 0.135, a: 1.0 };
        let border = ColorRgba { r: 0.22, g: 0.24, b: 0.30, a: 1.0 };
        let text_hi = ColorRgba { r: 0.94, g: 0.95, b: 0.98, a: 1.0 };
        let text_lo = ColorRgba { r: 0.64, g: 0.68, b: 0.76, a: 1.0 };
        let accent = ColorRgba { r: 0.23, g: 0.51, b: 0.96, a: 1.0 };

        let content_clip = Rect::new(0.0, HEADER_H, w, (h - HEADER_H).max(1.0));
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, 0.0, w, HEADER_H), color: header_bg });
        dl.push(DrawCommand::Hairline { x0: 0.0, y0: HEADER_H - 0.5, x1: w, y1: HEADER_H - 0.5, color: border });

        let mut visible_count = 0usize;
        let first_visible;
        dl.push(DrawCommand::PushClip { rect: content_clip });

        let vp_w = (w - PAD * 2.0).max(200.0);
        let vp_h = (h - HEADER_H - PAD * 2.0).max(200.0);
        match self.mode {
            LayoutMode::Grid => {
                let grid = GridTemplate::auto_fit(vp_w, 220.0, GAP, GAP, 178.0);
                let cols = grid.columns.max(1) as usize;
                let stride_y = grid.row_height + grid.row_gap;
                let start_row = ((self.scroll / stride_y).floor() as usize).saturating_sub(1);
                let end_row = ((self.scroll + vp_h) / stride_y).ceil() as usize + 1;
                let start_idx = (start_row * cols).min(TOTAL_ITEMS);
                let end_idx = ((end_row + 1) * cols).min(TOTAL_ITEMS);
                first_visible = start_idx;
                let container = LayoutRect { x: PAD, y: HEADER_H + PAD - self.scroll, width: vp_w, height: vp_h };
                for idx in start_idx..end_idx {
                    let cell = grid.cell_rect(container, idx);
                    let card = Rect::new(cell.x, cell.y, cell.width, cell.height);
                    let thumb = Rect::new(card.x, card.y, card.width, (card.height - CARD_CAPTION_H).max(40.0));
                    if card.y + card.height < HEADER_H || card.y > h {
                        continue;
                    }
                    self.cache.ensure_uploaded(backend, idx as u64);
                    dl.push(DrawCommand::RoundedRect { rect: card, radius: 10.0, color: card_bg });
                    dl.push(DrawCommand::RoundedBorder { rect: card, radius: 10.0, width: 1.0, color: border });
                    dl.push(DrawCommand::RoundedImage {
                        rect: thumb,
                        radius: 10.0,
                        texture_id: idx as u64,
                        tint: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                    });
                    dl.push(DrawCommand::AlignedTextRun {
                        rect: Rect::new(card.x + 10.0, thumb.y + thumb.height, card.width - 20.0, CARD_CAPTION_H),
                        text: format!("Item #{idx:04}  ({TEX_W}×{TEX_H})"),
                        font_size: 11.5,
                        style: TextWeightStyle::SansMedium,
                        align: TextAlign::Start,
                        color: text_lo,
                    });
                    visible_count += 1;
                }
            }
            LayoutMode::Row => {
                let card_w = 260.0;
                let card_h = (vp_h - 40.0).clamp(180.0, 260.0);
                let stride_x = card_w + GAP;
                let start_idx = ((self.scroll / stride_x).floor() as usize).saturating_sub(1);
                let end_idx = (((self.scroll + vp_w) / stride_x).ceil() as usize + 2).min(TOTAL_ITEMS);
                first_visible = start_idx;
                let y = HEADER_H + (h - HEADER_H - card_h) * 0.5;
                for idx in start_idx..end_idx {
                    let x = PAD + idx as f32 * stride_x - self.scroll;
                    if x + card_w < 0.0 || x > w {
                        continue;
                    }
                    let card = Rect::new(x, y, card_w, card_h);
                    let thumb = Rect::new(card.x, card.y, card.width, (card.height - CARD_CAPTION_H).max(40.0));
                    self.cache.ensure_uploaded(backend, idx as u64);
                    dl.push(DrawCommand::RoundedRect { rect: card, radius: 10.0, color: card_bg });
                    dl.push(DrawCommand::RoundedBorder { rect: card, radius: 10.0, width: 1.0, color: border });
                    dl.push(DrawCommand::RoundedImage {
                        rect: thumb,
                        radius: 10.0,
                        texture_id: idx as u64,
                        tint: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                    });
                    dl.push(DrawCommand::AlignedTextRun {
                        rect: Rect::new(card.x + 10.0, thumb.y + thumb.height, card.width - 20.0, CARD_CAPTION_H),
                        text: format!("Item #{idx:04}  ({TEX_W}×{TEX_H})"),
                        font_size: 11.5,
                        style: TextWeightStyle::SansMedium,
                        align: TextAlign::Start,
                        color: text_lo,
                    });
                    visible_count += 1;
                }
            }
        }
        dl.push(DrawCommand::PopClip);

        // Header HUD + GPU counters + layout toggle button
        let vram_mb = (self.cache.len() * TEX_BYTES) as f32 / (1024.0 * 1024.0);
        let st = &backend.stats;
        let full_renders = st.full_backdrop_renders;
        let dmg_hits = st.backdrop_cache_hits;
        let dmg_pct = if st.total_pixels > 0 {
            st.damage_pixels as f32 / st.total_pixels as f32 * 100.0
        } else {
            0.0
        };
        let rss_mb = self.res.rss_mb();
        let cpu_pct = self.res.cpu_pct();
        let hud = format!(
            "Vis {visible_count} (#{first_visible}) · LRU {}/{MAX_GPU_TEXTURES} ({vram_mb:.0}MB) · RSS {rss_mb:.0}MB CPU {cpu_pct:.0}% · Work {:.2}ms / Frame {:.1}ms · FPS avg {fps_avg:.0} med {fps_med:.0} min {fps_min:.0} max {fps_max:.0}",
            self.cache.len(),
            self.last_cpu_ms,
            self.last_frame_ms,
        );
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(PAD, 0.0, (w - 156.0).max(120.0), HEADER_H),
            text: hud,
            font_size: 11.0,
            style: TextWeightStyle::SansMedium,
            align: TextAlign::Start,
            color: text_hi,
        });
        let toggle_lbl = match self.mode {
            LayoutMode::Grid => "Switch to Row",
            LayoutMode::Row => "Switch to Grid",
        };
        self.toggle_rect = Rect::new(w - PAD - 128.0, 11.0, 128.0, 30.0);
        dl.push(DrawCommand::RoundedRect { rect: self.toggle_rect, radius: 7.0, color: accent });
        dl.push(DrawCommand::AlignedTextRun {
            rect: self.toggle_rect,
            text: toggle_lbl.into(),
            font_size: 12.0,
            style: TextWeightStyle::SansMedium,
            align: TextAlign::Center,
            color: text_hi,
        });

        backend.set_clear_color(f64::from(bg.r), f64::from(bg.g), f64::from(bg.b), 1.0);
        backend.begin_frame();
        backend.begin_overlay();
        backend.submit_overlay_styled(&dl, w, h, FontStyle::Sans);
        self.last_cpu_ms = t0.elapsed().as_secs_f32() * 1000.0;
        backend.present();
        self.last_frame_ms = t0.elapsed().as_secs_f32() * 1000.0;

        if t0.duration_since(self.last_log) >= Duration::from_millis(500) {
            self.last_log = t0;
            let mode_s = match self.mode { LayoutMode::Grid => "grid", LayoutMode::Row => "row" };
            let line = format!(
                "mode={mode_s} first={first_visible} vis={visible_count} lru={} vram_mb={vram_mb:.1} rss_mb={rss_mb:.1} cpu_pct={cpu_pct:.1} work_ms={:.2} frame_ms={:.2} fps_avg={fps_avg:.1} fps_med={fps_med:.1} fps_min={fps_min:.1} fps_max={fps_max:.1} full={} dmg_hits={} dmg_pct={dmg_pct:.1}\n",
                self.cache.len(),
                self.last_cpu_ms,
                self.last_frame_ms,
                full_renders,
                dmg_hits,
            );
            print!("{line}");
            if let Some(ref mut f) = self.log_file {
                let _ = f.write_all(line.as_bytes());
                let _ = f.flush();
            }
        }
    }

    fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            LayoutMode::Grid => LayoutMode::Row,
            LayoutMode::Row => LayoutMode::Grid,
        };
        self.scroll = 0.0;
        self.scroll_axis = None;
    }
}

impl ApplicationHandler for GalleryApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Astra UI — 5,000 Virtualized Thumbnails")
            .with_inner_size(LogicalSize::new(1180.0, 760.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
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
            WindowEvent::Resized(sz) => {
                if let Some(ref mut b) = self.backend {
                    b.on_resize(sz.width, sz.height);
                }
                self.size = (sz.width as f32 / self.scale as f32, sz.height as f32 / self.scale as f32);
                if let Some(ref w) = self.window { w.request_redraw(); }
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                if phase == TouchPhase::Started {
                    self.scroll_axis = None;
                }
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x * 48.0, -y * 48.0),
                    MouseScrollDelta::PixelDelta(p) => (-(p.x as f32) / self.scale as f32, -(p.y as f32) / self.scale as f32),
                };
                self.scroll += match self.mode {
                    LayoutMode::Grid => dy,
                    LayoutMode::Row => {
                        let axis = match self.scroll_axis {
                            Some(locked) => locked,
                            None if dx.abs() > 0.1 || dy.abs() > 0.1 => {
                                let chosen = if dx.abs() >= dy.abs() {
                                    ScrollAxis::Horizontal
                                } else {
                                    ScrollAxis::Vertical
                                };
                                self.scroll_axis = Some(chosen);
                                chosen
                            }
                            None => ScrollAxis::Horizontal,
                        };
                        match axis {
                            ScrollAxis::Horizontal => dx,
                            ScrollAxis::Vertical => dy,
                        }
                    }
                };
                if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    self.scroll_axis = None;
                }
                self.scroll = self.scroll.clamp(0.0, self.max_scroll());
                if let Some(ref w) = self.window { w.request_redraw(); }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Space | NamedKey::Tab) => self.toggle_mode(),
                    Key::Named(NamedKey::Home) => self.scroll = 0.0,
                    Key::Named(NamedKey::End) => self.scroll = self.max_scroll(),
                    _ => return,
                }
                if let Some(ref w) = self.window { w.request_redraw(); }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32 / self.scale as f32, position.y as f32 / self.scale as f32);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (x, y) = self.cursor;
                let r = self.toggle_rect;
                if x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height {
                    self.toggle_mode();
                    if let Some(ref w) = self.window { w.request_redraw(); }
                }
            }
            WindowEvent::RedrawRequested => self.render(),
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = GalleryApp::new();
    event_loop.run_app(&mut app).expect("run loop");
}
