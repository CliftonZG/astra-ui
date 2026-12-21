//! AgentM Studio — Astra UI Native Shell Prototype (`wgpu` + Metal + Swash/Rustybuzz + Scissor Clipping).
//!
//! Run with:
//! `cargo run -p astra-render-wgpu --example studio_shell`

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, RenderBackend};
use astra_render_wgpu::WgpuBackend;
use astra_text::FontStyle;
use astra_widgets::{ScrollState, TextInputState, TreeNode, TreeViewState};
use std::collections::BTreeMap;
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusPane {
    Editor,
    AiPrompt,
}

#[derive(Clone)]
struct HitZone {
    rect: Rect,
    action: HitAction,
}

#[derive(Clone)]
enum HitAction {
    TreeNode(String),
    Tab(String),
    ToggleTheme,
    FocusEditor,
    FocusAiPrompt,
}

struct Palette {
    bg: ColorRgba,
    chrome: ColorRgba,
    panel: ColorRgba,
    surface: ColorRgba,
    border: ColorRgba,
    fg: ColorRgba,
    muted: ColorRgba,
    accent: ColorRgba,
    accent_soft: ColorRgba,
    selection: ColorRgba,
    green: ColorRgba,
}

impl Palette {
    fn dark() -> Self {
        Self {
            bg: rgba(0.067, 0.075, 0.094, 1.0),
            chrome: rgba(0.090, 0.102, 0.125, 1.0),
            panel: rgba(0.082, 0.092, 0.114, 1.0),
            surface: rgba(0.125, 0.141, 0.173, 1.0),
            border: rgba(0.195, 0.220, 0.270, 1.0),
            fg: rgba(0.910, 0.925, 0.955, 1.0),
            muted: rgba(0.540, 0.590, 0.675, 1.0),
            accent: rgba(0.240, 0.530, 0.970, 1.0),
            accent_soft: rgba(0.240, 0.530, 0.970, 0.18),
            selection: rgba(0.240, 0.530, 0.970, 0.24),
            green: rgba(0.300, 0.780, 0.520, 1.0),
        }
    }

    fn light() -> Self {
        Self {
            bg: rgba(0.975, 0.978, 0.985, 1.0),
            chrome: rgba(0.945, 0.950, 0.962, 1.0),
            panel: rgba(0.958, 0.962, 0.972, 1.0),
            surface: rgba(1.000, 1.000, 1.000, 1.0),
            border: rgba(0.820, 0.840, 0.880, 1.0),
            fg: rgba(0.110, 0.130, 0.165, 1.0),
            muted: rgba(0.410, 0.455, 0.525, 1.0),
            accent: rgba(0.155, 0.470, 0.910, 1.0),
            accent_soft: rgba(0.155, 0.470, 0.910, 0.14),
            selection: rgba(0.155, 0.470, 0.910, 0.18),
            green: rgba(0.110, 0.620, 0.360, 1.0),
        }
    }
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorRgba {
    ColorRgba { r, g, b, a }
}

struct StudioShellApp {
    window: Option<Arc<Window>>,
    backend: Option<WgpuBackend>,
    logical_size: (f32, f32),
    scale_factor: f64,
    dark_mode: bool,
    focus: FocusPane,
    cursor_pos: (f32, f32),
    hit_zones: Vec<HitZone>,

    tree: TreeViewState,
    open_tabs: Vec<String>,
    active_file: String,
    buffers: BTreeMap<String, TextInputState>,
    editor_scroll: ScrollState,
    ai_scroll: ScrollState,
    ai_prompt: TextInputState,
    ai_messages: Vec<(bool, String)>,
}

impl StudioShellApp {
    fn new() -> Self {
        let tree = TreeViewState::new(vec![
            TreeNode { id: "d-studio".into(), label: "agentim-studio".into(), is_dir: true, depth: 0, expanded: true },
            TreeNode { id: "d-core".into(), label: "core-rust".into(), is_dir: true, depth: 1, expanded: true },
            TreeNode { id: "main.rs".into(), label: "lib.rs".into(), is_dir: false, depth: 2, expanded: false },
            TreeNode { id: "canvas.rs".into(), label: "spatial_canvas_ffi.rs".into(), is_dir: false, depth: 2, expanded: false },
            TreeNode { id: "d-astra".into(), label: "astra-ui".into(), is_dir: true, depth: 0, expanded: true },
            TreeNode { id: "counter.rs".into(), label: "counter.rs".into(), is_dir: false, depth: 1, expanded: false },
            TreeNode { id: "shader.wgsl".into(), label: "shader.wgsl".into(), is_dir: false, depth: 1, expanded: false },
            TreeNode { id: "README.md".into(), label: "README.md".into(), is_dir: false, depth: 0, expanded: false },
        ]);

        let mut buffers = BTreeMap::new();
        buffers.insert(
            "main.rs".into(),
            TextInputState::new(
                "//! AgentM Studio Core — Native Rust Engine\n\
                 \n\
                 pub use spatial_canvas_engine as spatial_canvas;\n\
                 pub use workspace_layout_engine as workspace_layout;\n\
                 pub use keymap_and_commands_engine as keymap_commands;\n\
                 pub use ui_surface_inspector_engine as surface_inspector;\n\
                 \n\
                 pub fn bootstrap_studio() {\n\
                     println!(\"Astra UI + Metal shell ready!\");\n\
                 }\n\
                 \n\
                 // Try typing right here! Arrow keys, Backspace, Enter work.\n\
                 // Scroll smoothly with your trackpad or mouse wheel.\n",
            ),
        );
        buffers.insert(
            "canvas.rs".into(),
            TextInputState::new(
                "//! C-ABI Bridge for Clean Canvas Mode\n\
                 \n\
                 pub extern \"C\" fn agentm_canvas_state_json() -> *mut c_char {\n\
                     // Backed by spatial-canvas-engine (JSON Canvas 1.0)\n\
                     // Zero blocking I/O on main UI thread.\n\
                 }\n",
            ),
        );
        buffers.insert(
            "counter.rs".into(),
            TextInputState::new(
                "use astra::prelude::*;\n\
                 \n\
                 #[component]\n\
                 fn counter(count: i32) -> impl View {\n\
                     VStack::new(16.0)\n\
                         .push(Text::new(\"My Counter\").font_size(28.0))\n\
                         .push(Text::new(format!(\"Count: {count}\")))\n\
                         .push(Button::new(\"Increment\").style(ButtonStyle::Primary))\n\
                         .padding(24.0)\n\
                 }\n",
            ),
        );
        buffers.insert(
            "shader.wgsl".into(),
            TextInputState::new(
                "// Unified SDF + Swash R8 Glyph Atlas Shader\n\
                 fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {\n\
                     let q = abs(p) - b + vec2<f32>(r, r);\n\
                     return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;\n\
                 }\n",
            ),
        );
        buffers.insert(
            "README.md".into(),
            TextInputState::new(
                "# AgentM Studio on Astra UI\n\
                 \n\
                 - GPU Backend: wgpu + Metal (SDF shapes, soft shadows, scissor clips)\n\
                 - Typography: fontdb + rustybuzz + swash R8 glyph atlas\n\
                 - State: fine-grained signals, memos, scoped disposal\n\
                 - Next milestone: wire RustCoreBridge FFI directly into Astra UI\n",
            ),
        );

        let mut app = Self {
            window: None,
            backend: None,
            logical_size: (1280.0, 800.0),
            scale_factor: 2.0,
            dark_mode: true,
            focus: FocusPane::Editor,
            cursor_pos: (0.0, 0.0),
            hit_zones: Vec::new(),
            tree,
            open_tabs: vec!["main.rs".into(), "counter.rs".into(), "README.md".into()],
            active_file: "main.rs".into(),
            buffers,
            editor_scroll: ScrollState::new(),
            ai_scroll: ScrollState::new(),
            ai_prompt: TextInputState::new(""),
            ai_messages: vec![
                (false, "Welcome to AgentM Studio running on Astra UI + Metal!".into()),
                (false, "Real fontdb/rustybuzz/swash text atlas & SDF rounded UI are live.".into()),
                (true, "How close is this to replacing SwiftUI on macOS?".into()),
                (false, "Rendering, clipping, text shaping, tree view, editor buffer, and AI pane are already native Rust!".into()),
            ],
        };
        app.tree.select("main.rs");
        app
    }

    fn request_redraw(&self) {
        if let Some(ref w) = self.window {
            w.request_redraw();
        }
    }

    fn open_file(&mut self, id: &str) {
        if !self.buffers.contains_key(id) {
            return;
        }
        if !self.open_tabs.iter().any(|t| t == id) {
            self.open_tabs.push(id.to_string());
        }
        self.active_file = id.to_string();
        self.tree.select(id);
        self.editor_scroll.offset_y = 0.0;
        self.focus = FocusPane::Editor;
    }

    fn render_frame(&mut self) {
        let Some(ref mut backend) = self.backend else {
            return;
        };
        let (w, h) = self.logical_size;
        let pal = if self.dark_mode { Palette::dark() } else { Palette::light() };
        backend.set_clear_color(pal.bg.r as f64, pal.bg.g as f64, pal.bg.b as f64, 1.0);

        let toolbar_h = 44.0;
        let status_h = 28.0;
        let sidebar_w = 244.0;
        let ai_w = 328.0;
        let body_y = toolbar_h;
        let body_h = (h - toolbar_h - status_h).max(120.0);
        let editor_x = sidebar_w;
        let editor_w = (w - sidebar_w - ai_w).max(220.0);
        let ai_x = editor_x + editor_w;

        self.hit_zones.clear();
        let mut ui = DisplayList::new();
        let mut mono = DisplayList::new();

        // 1. Top Toolbar
        ui.push(DrawCommand::FillRect { rect: Rect::new(0.0, 0.0, w, toolbar_h), color: pal.chrome });
        ui.push(DrawCommand::FillRect { rect: Rect::new(0.0, toolbar_h - 1.0, w, 1.0), color: pal.border });
        ui.push(DrawCommand::RoundedRect { rect: Rect::new(14.0, 9.0, 26.0, 26.0), radius: 7.0, color: pal.accent });
        ui.push(DrawCommand::TextRun { origin: (21.0, 14.0), text: "A".into(), font_size: 14.0, color: rgba(1.0, 1.0, 1.0, 1.0) });
        ui.push(DrawCommand::TextRun { origin: (48.0, 13.0), text: "AgentM Studio".into(), font_size: 14.0, color: pal.fg });
        ui.push(DrawCommand::RoundedRect { rect: Rect::new(164.0, 11.0, 108.0, 22.0), radius: 6.0, color: pal.accent_soft });
        ui.push(DrawCommand::TextRun { origin: (174.0, 15.0), text: "Astra UI • Metal".into(), font_size: 11.5, color: pal.accent });

        // Theme toggle button
        let theme_rect = Rect::new(w - 118.0, 9.0, 104.0, 26.0);
        ui.push(DrawCommand::RoundedRect { rect: theme_rect, radius: 7.0, color: pal.surface });
        ui.push(DrawCommand::RoundedBorder { rect: theme_rect, radius: 7.0, width: 1.0, color: pal.border });
        let theme_lbl = if self.dark_mode { "Light Mode" } else { "Dark Mode" };
        ui.push(DrawCommand::TextRun { origin: (theme_rect.x + 14.0, theme_rect.y + 5.5), text: theme_lbl.into(), font_size: 12.0, color: pal.fg });
        self.hit_zones.push(HitZone { rect: theme_rect, action: HitAction::ToggleTheme });

        // 2. Left Explorer Sidebar (scissor clipped)
        ui.push(DrawCommand::FillRect { rect: Rect::new(0.0, body_y, sidebar_w, body_h), color: pal.panel });
        ui.push(DrawCommand::FillRect { rect: Rect::new(sidebar_w - 1.0, body_y, 1.0, body_h), color: pal.border });
        ui.push(DrawCommand::TextRun { origin: (14.0, body_y + 12.0), text: "EXPLORER".into(), font_size: 11.0, color: pal.muted });
        ui.push(DrawCommand::PushClip { rect: Rect::new(0.0, body_y + 32.0, sidebar_w - 1.0, body_h - 32.0) });

        let mut row_y = body_y + 36.0;
        for node in self.tree.visible_nodes() {
            let row_rect = Rect::new(8.0, row_y, sidebar_w - 16.0, 25.0);
            let is_selected = self.tree.selected_id.as_deref() == Some(node.id.as_str());
            if is_selected {
                ui.push(DrawCommand::RoundedRect { rect: row_rect, radius: 6.0, color: pal.selection });
            }
            let indent = 16.0 + node.depth as f32 * 14.0;
            let prefix = if node.is_dir { if node.expanded { "v " } else { "> " } } else { "  " };
            ui.push(DrawCommand::TextRun {
                origin: (indent, row_y + 4.5),
                text: format!("{prefix}{}", node.label),
                font_size: 12.5,
                color: if is_selected { pal.accent } else if node.is_dir { pal.fg } else { pal.muted },
            });
            self.hit_zones.push(HitZone { rect: row_rect, action: HitAction::TreeNode(node.id.clone()) });
            row_y += 26.0;
        }
        ui.push(DrawCommand::PopClip);

        // 3. Center Tab Bar + Editable Code Editor
        let tab_h = 34.0;
        ui.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y, editor_w, tab_h), color: pal.chrome });
        ui.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y + tab_h - 1.0, editor_w, 1.0), color: pal.border });
        let mut tx = editor_x + 8.0;
        for tab in &self.open_tabs {
            let tw = (tab.len() as f32 * 8.0 + 30.0).max(86.0);
            let tab_rect = Rect::new(tx, body_y + 5.0, tw, 24.0);
            let active = tab == &self.active_file;
            if active {
                ui.push(DrawCommand::RoundedRect { rect: tab_rect, radius: 6.0, color: pal.bg });
                ui.push(DrawCommand::RoundedBorder { rect: tab_rect, radius: 6.0, width: 1.0, color: pal.border });
            }
            ui.push(DrawCommand::TextRun {
                origin: (tx + 12.0, body_y + 9.0),
                text: tab.clone(),
                font_size: 12.0,
                color: if active { pal.fg } else { pal.muted },
            });
            self.hit_zones.push(HitZone { rect: tab_rect, action: HitAction::Tab(tab.clone()) });
            tx += tw + 6.0;
        }

        let ed_rect = Rect::new(editor_x, body_y + tab_h, editor_w, body_h - tab_h);
        self.hit_zones.push(HitZone { rect: ed_rect, action: HitAction::FocusEditor });
        if self.focus == FocusPane::Editor {
            ui.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y + tab_h, editor_w, 2.0), color: pal.accent });
        }

        mono.push(DrawCommand::PushClip { rect: ed_rect });
        if let Some(buf) = self.buffers.get(&self.active_file) {
            let (cur_line, cur_col) = buf.line_col();
            let line_h = 22.0;
            let start_y = ed_rect.y + 14.0 - self.editor_scroll.offset_y;
            for (i, line) in buf.text.split('\n').enumerate() {
                let ly = start_y + i as f32 * line_h;
                if i + 1 == cur_line && self.focus == FocusPane::Editor {
                    mono.push(DrawCommand::FillRect { rect: Rect::new(ed_rect.x, ly - 2.0, editor_w, line_h), color: pal.accent_soft });
                }
                mono.push(DrawCommand::TextRun {
                    origin: (ed_rect.x + 14.0, ly),
                    text: format!("{:>3}", i + 1),
                    font_size: 12.5,
                    color: pal.muted,
                });
                mono.push(DrawCommand::TextRun {
                    origin: (ed_rect.x + 56.0, ly),
                    text: line.to_string(),
                    font_size: 13.0,
                    color: pal.fg,
                });
                if i + 1 == cur_line && self.focus == FocusPane::Editor {
                    let cx = ed_rect.x + 56.0 + (cur_col.saturating_sub(1) as f32) * 7.8;
                    mono.push(DrawCommand::FillRect { rect: Rect::new(cx, ly, 2.0, 17.0), color: pal.accent });
                }
            }
        }
        mono.push(DrawCommand::PopClip);

        // 4. Right AI Assistant Pane (scissor clipped + soft-shadow cards)
        ui.push(DrawCommand::FillRect { rect: Rect::new(ai_x, body_y, ai_w, body_h), color: pal.panel });
        ui.push(DrawCommand::FillRect { rect: Rect::new(ai_x, body_y, 1.0, body_h), color: pal.border });
        ui.push(DrawCommand::TextRun { origin: (ai_x + 16.0, body_y + 12.0), text: "AI ASSISTANT".into(), font_size: 11.0, color: pal.muted });

        let msgs_clip = Rect::new(ai_x + 1.0, body_y + 32.0, ai_w - 2.0, body_h - 92.0);
        ui.push(DrawCommand::PushClip { rect: msgs_clip });
        let mut my = body_y + 38.0 - self.ai_scroll.offset_y;
        for (is_user, text) in &self.ai_messages {
            let lines = wrap_chars(text, 34);
            let ch = 16.0 + lines.len() as f32 * 18.0;
            let card = Rect::new(ai_x + 14.0, my, ai_w - 28.0, ch);
            ui.push(DrawCommand::Shadow { rect: card, radius: 10.0, blur: 6.0, color: rgba(0.0, 0.0, 0.0, 0.16) });
            ui.push(DrawCommand::RoundedRect { rect: card, radius: 10.0, color: if *is_user { pal.accent_soft } else { pal.surface } });
            ui.push(DrawCommand::RoundedBorder { rect: card, radius: 10.0, width: 1.0, color: if *is_user { pal.accent } else { pal.border } });
            for (li, l) in lines.iter().enumerate() {
                ui.push(DrawCommand::TextRun { origin: (card.x + 12.0, card.y + 8.0 + li as f32 * 18.0), text: l.clone(), font_size: 12.5, color: pal.fg });
            }
            my += ch + 10.0;
        }
        ui.push(DrawCommand::PopClip);

        // AI Prompt Input Box
        let prompt_rect = Rect::new(ai_x + 14.0, body_y + body_h - 50.0, ai_w - 28.0, 36.0);
        ui.push(DrawCommand::RoundedRect { rect: prompt_rect, radius: 9.0, color: pal.surface });
        ui.push(DrawCommand::RoundedBorder {
            rect: prompt_rect,
            radius: 9.0,
            width: if self.focus == FocusPane::AiPrompt { 1.5 } else { 1.0 },
            color: if self.focus == FocusPane::AiPrompt { pal.accent } else { pal.border },
        });
        let p_text = if self.ai_prompt.text.is_empty() {
            "Ask Astra AI (click & press Enter)..."
        } else {
            &self.ai_prompt.text
        };
        ui.push(DrawCommand::TextRun {
            origin: (prompt_rect.x + 12.0, prompt_rect.y + 10.0),
            text: p_text.to_string(),
            font_size: 12.0,
            color: if self.ai_prompt.text.is_empty() { pal.muted } else { pal.fg },
        });
        self.hit_zones.push(HitZone { rect: prompt_rect, action: HitAction::FocusAiPrompt });

        // 5. Bottom Status Bar
        let sy = h - status_h;
        ui.push(DrawCommand::FillRect { rect: Rect::new(0.0, sy, w, status_h), color: pal.chrome });
        ui.push(DrawCommand::FillRect { rect: Rect::new(0.0, sy, w, 1.0), color: pal.border });
        let (line, col) = self.buffers.get(&self.active_file).map_or((1, 1), TextInputState::line_col);
        let status = format!(
            "{}   Ln {}, Col {}   UTF-8   Atlas Glyphs: {}   Frames: {}",
            self.active_file,
            line,
            col,
            backend.atlas_glyph_count(),
            backend.frames_presented + 1
        );
        ui.push(DrawCommand::TextRun { origin: (14.0, sy + 6.5), text: status, font_size: 11.5, color: pal.muted });
        ui.push(DrawCommand::TextRun { origin: (w - 134.0, sy + 6.5), text: "LIVE METAL GPU".into(), font_size: 11.5, color: pal.green });

        backend.begin_frame();
        backend.submit_display_list_styled(&ui, w, h, FontStyle::Sans);
        backend.submit_display_list_styled(&mono, w, h, FontStyle::Mono);
        backend.present();
    }
}

fn wrap_chars(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.len() + word.len() + 1 > max_chars {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

impl ApplicationHandler for StudioShellApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("AgentM Studio — Astra UI Native Shell (wgpu + Metal)")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0));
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
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(ref mut backend) = self.backend {
                    backend.on_resize(size.width, size.height);
                }
                self.logical_size = (
                    size.width as f32 / self.scale_factor as f32,
                    size.height as f32 / self.scale_factor as f32,
                );
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                if let Some(ref mut backend) = self.backend {
                    backend.set_scale_factor(scale_factor);
                }
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (
                    position.x as f32 / self.scale_factor as f32,
                    position.y as f32 / self.scale_factor as f32,
                );
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 28.0,
                    MouseScrollDelta::PixelDelta(pos) => -(pos.y as f32) / self.scale_factor as f32,
                };
                if self.cursor_pos.0 > self.logical_size.0 - 328.0 {
                    self.ai_scroll.scroll_by(dy, 500.0, 900.0);
                } else {
                    self.editor_scroll.scroll_by(dy, 500.0, 1200.0);
                }
                self.request_redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (x, y) = self.cursor_pos;
                if let Some(zone) = self
                    .hit_zones
                    .iter()
                    .rev()
                    .find(|z| x >= z.rect.x && x <= z.rect.x + z.rect.width && y >= z.rect.y && y <= z.rect.y + z.rect.height)
                    .cloned()
                {
                    match zone.action {
                        HitAction::ToggleTheme => self.dark_mode = !self.dark_mode,
                        HitAction::FocusEditor => self.focus = FocusPane::Editor,
                        HitAction::FocusAiPrompt => self.focus = FocusPane::AiPrompt,
                        HitAction::Tab(id) => self.open_file(&id),
                        HitAction::TreeNode(id) => {
                            if !self.tree.toggle_expand(&id) {
                                self.open_file(&id);
                            }
                        }
                    }
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Named(NamedKey::Backspace) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) { b.backspace(); }
                            }
                            FocusPane::AiPrompt => self.ai_prompt.backspace(),
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) { b.move_left(); }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) { b.move_right(); }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Enter) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) { b.newline(); }
                            }
                            FocusPane::AiPrompt => {
                                let msg = self.ai_prompt.text.trim().to_string();
                                if !msg.is_empty() {
                                    self.ai_messages.push((true, msg.clone()));
                                    self.ai_messages.push((false, format!("Astra received: \"{msg}\" — ready to wire core-rust FFI.")));
                                    self.ai_prompt.set_text("");
                                }
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Space) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) { b.insert_char(' '); }
                            }
                            FocusPane::AiPrompt => self.ai_prompt.insert_char(' '),
                        }
                        self.request_redraw();
                    }
                    Key::Character(ref s) => {
                        for ch in s.chars() {
                            match self.focus {
                                FocusPane::Editor => {
                                    if let Some(b) = self.buffers.get_mut(&self.active_file) { b.insert_char(ch); }
                                }
                                FocusPane::AiPrompt => self.ai_prompt.insert_char(ch),
                            }
                        }
                        self.request_redraw();
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = StudioShellApp::new();
    event_loop.run_app(&mut app).expect("run event loop");
}
