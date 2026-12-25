//! Astra UI IDE Shell Example with retained multi-layer partial-damage
//! compositing and demand-driven `ControlFlow::WaitUntil` caret blinking (0% idle waste).
//!
//! Run with:
//! `cargo run -p astra-render-wgpu --example studio_shell`

use astra_render::{
    ColorRgba, DisplayList, DrawCommand, FramePlan, LayerId, Rect, RenderBackend, RenderTree,
};
use astra_render_wgpu::WgpuBackend;
use astra_text::FontStyle;
use astra_widgets::{ScrollState, TextInputState, TreeNode, TreeViewState};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const BLINK_INTERVAL: Duration = Duration::from_millis(530);
const NODE_TOOLBAR: u64 = 1;
const NODE_EXPLORER: u64 = 2;
const NODE_EDITOR: u64 = 3;
const NODE_AI: u64 = 4;
const NODE_STATUS: u64 = 5;
const NODE_CARET_OVERLAY: u64 = 100;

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
    ToggleDamageBox,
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
            green: rgba(0.250, 0.820, 0.480, 1.0),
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
    window_focused: bool,
    show_damage_box: bool,
    focus: FocusPane,
    cursor_pos: (f32, f32),
    hit_zones_by_node: BTreeMap<u64, Vec<HitZone>>,

    // Real demand-driven caret blink state (Overlay layer only!)
    caret_visible: bool,
    next_blink: Instant,

    // Multi-layer retained render tree
    render_tree: RenderTree,
    backdrop_mono_list: DisplayList,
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
            TreeNode {
                id: "d-studio".into(),
                label: "agentim-studio".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
            },
            TreeNode {
                id: "d-core".into(),
                label: "core-rust".into(),
                is_dir: true,
                depth: 1,
                expanded: true,
            },
            TreeNode {
                id: "main.rs".into(),
                label: "lib.rs".into(),
                is_dir: false,
                depth: 2,
                expanded: false,
            },
            TreeNode {
                id: "canvas.rs".into(),
                label: "spatial_canvas_ffi.rs".into(),
                is_dir: false,
                depth: 2,
                expanded: false,
            },
            TreeNode {
                id: "d-astra".into(),
                label: "astra-ui".into(),
                is_dir: true,
                depth: 0,
                expanded: true,
            },
            TreeNode {
                id: "counter.rs".into(),
                label: "counter.rs".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
            },
            TreeNode {
                id: "shader.wgsl".into(),
                label: "shader.wgsl".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
            },
            TreeNode {
                id: "README.md".into(),
                label: "README.md".into(),
                is_dir: false,
                depth: 0,
                expanded: false,
            },
        ]);

        let mut buffers = BTreeMap::new();
        buffers.insert(
            "main.rs".into(),
            TextInputState::new(
                "//! Astra UI — Partial-Damage Retained Layer Engine\n\
                 \n\
                 // Watch the window title while the caret blinks!\n\
                 // Partial Hits climbs every 530ms while Full stays frozen.\n\
                 // Only the tiny 2x17px caret rect is DMA-restored & scissored.\n\
                 \n\
                 pub fn blink_fast_path() {\n\
                     // 0 backdrop tessellation\n\
                     // 0 backdrop vertex uploads\n\
                     // 0% CPU wakeups when window is unfocused\n\
                 }\n\
                 \n\
                 // Click 'Damage Box' in the toolbar to highlight the rect.\n",
            ),
        );
        buffers.insert(
            "canvas.rs".into(),
            TextInputState::new(
                "//! C-ABI Bridge for Clean Canvas Mode\n\
                 \n\
                 pub extern \"C\" fn agentm_canvas_state_json() -> *mut c_char {\n\
                     // Backed by spatial-canvas-engine (JSON Canvas 1.0)\n\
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
                         .push(Button::new(\"Increment\").style(ButtonStyle::Primary))\n\
                 }\n",
            ),
        );
        buffers.insert(
            "shader.wgsl".into(),
            TextInputState::new(
                "// Unified SDF + Swash R8 Atlas + Offscreen Blit Shader\n\
                 fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {\n\
                     let q = abs(p) - b + vec2<f32>(r, r);\n\
                     return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;\n\
                 }\n",
            ),
        );
        buffers.insert(
            "README.md".into(),
            TextInputState::new(
                "# Astra UI — Deep Retained Architecture\n\
                 \n\
                 - LayerId::BACKDROP cached in offscreen GPU texture\n\
                 - LayerId::OVERLAY updated via sub-rect copy + scissor\n\
                 - Grow-only GPU vertex buffers (zero blink allocations)\n\
                 - ControlFlow::WaitUntil sleeps cleanly between blinks\n",
            ),
        );

        let full = Rect::new(0.0, 0.0, 1280.0, 800.0);
        let mut render_tree = RenderTree::new();
        render_tree.insert_on_layer(NODE_TOOLBAR, LayerId::BACKDROP, full, None);
        render_tree.insert_on_layer(NODE_EXPLORER, LayerId::BACKDROP, full, None);
        render_tree.insert_on_layer(NODE_EDITOR, LayerId::BACKDROP, full, None);
        render_tree.insert_on_layer(NODE_AI, LayerId::BACKDROP, full, None);
        render_tree.insert_on_layer(NODE_STATUS, LayerId::BACKDROP, full, None);
        render_tree.insert_on_layer(
            NODE_CARET_OVERLAY,
            LayerId::OVERLAY,
            Rect::new(300.0, 92.0, 2.0, 18.0),
            None,
        );

        let mut app = Self {
            window: None,
            backend: None,
            logical_size: (1280.0, 800.0),
            scale_factor: 2.0,
            dark_mode: true,
            window_focused: true,
            show_damage_box: true,
            focus: FocusPane::Editor,
            cursor_pos: (0.0, 0.0),
            hit_zones_by_node: BTreeMap::new(),
            caret_visible: true,
            next_blink: Instant::now() + BLINK_INTERVAL,
            render_tree,
            backdrop_mono_list: DisplayList::new(),
            tree,
            open_tabs: vec!["main.rs".into(), "counter.rs".into(), "README.md".into()],
            active_file: "main.rs".into(),
            buffers,
            editor_scroll: ScrollState::new(),
            ai_scroll: ScrollState::new(),
            ai_prompt: TextInputState::new(""),
            ai_messages: vec![
                (false, "Partial-damage GPU compositing is LIVE.".into()),
                (false, "Watch the window title: Partial Hits climbs on every caret blink while Full stays frozen!".into()),
                (true, "Does it still draw the editor text when blinking?".into()),
                (false, "NO. Only the 2x17px caret rect is copied from backdrop_tex & scissored on composed_tex.".into()),
            ],
        };
        app.tree.select("main.rs");
        app
    }

    fn editor_bounds(&self) -> Rect {
        let toolbar_h = 44.0;
        let status_h = 28.0;
        let tab_h = 34.0;
        let sidebar_w = 244.0;
        let ai_w = 320.0;
        let body_h = (self.logical_size.1 - toolbar_h - status_h).max(160.0);
        let editor_w = (self.logical_size.0 - sidebar_w - ai_w).max(240.0);
        Rect::new(
            sidebar_w,
            toolbar_h + tab_h,
            editor_w,
            (body_h - tab_h).max(80.0),
        )
    }

    fn caret_rect(&self) -> Rect {
        let sidebar_w = 244.0;
        let toolbar_h = 44.0;
        let tab_h = 34.0;
        let line_h = 22.0;
        let (line, col) = self
            .buffers
            .get(&self.active_file)
            .map_or((1, 1), TextInputState::line_col);
        let cx = sidebar_w + 56.0 + (col.saturating_sub(1) as f32) * 7.8;
        let cy = toolbar_h + tab_h + 14.0 - self.editor_scroll.offset_y
            + (line.saturating_sub(1) as f32) * line_h;
        Rect::new(cx, cy, 2.0, 17.0)
    }

    fn mark_backdrop_all_dirty(&mut self) {
        for id in [
            NODE_TOOLBAR,
            NODE_EXPLORER,
            NODE_EDITOR,
            NODE_AI,
            NODE_STATUS,
        ] {
            self.render_tree.mark_paint_dirty(id);
        }
        self.refresh_caret_overlay(true);
    }

    fn refresh_caret_overlay(&mut self, force_visible: bool) {
        if force_visible {
            self.caret_visible = true;
            self.next_blink = Instant::now() + BLINK_INTERVAL;
        }
        let cr = self.caret_rect();
        // Expand by 3px so optional damage box fits cleanly inside the tracked rect.
        let padded = Rect::new(cr.x - 3.0, cr.y - 3.0, cr.width + 6.0, cr.height + 6.0);
        self.render_tree
            .set_clip_rect(NODE_CARET_OVERLAY, Some(self.editor_bounds()));
        self.render_tree.update_bounds(NODE_CARET_OVERLAY, padded);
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
        self.render_tree.mark_paint_dirty(NODE_EXPLORER);
        self.render_tree.mark_paint_dirty(NODE_EDITOR);
        self.render_tree.mark_paint_dirty(NODE_STATUS);
        self.refresh_caret_overlay(true);
    }

    fn render_frame(&mut self) {
        let caret_rect = self.caret_rect();
        let Some(ref mut backend) = self.backend else {
            return;
        };
        let (w, h) = self.logical_size;
        let viewport = Rect::new(0.0, 0.0, w, h);
        let pal = if self.dark_mode {
            Palette::dark()
        } else {
            Palette::light()
        };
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

        let caret_vis =
            self.caret_visible && self.window_focused && self.focus == FocusPane::Editor;
        let show_dmg = self.show_damage_box;
        let dark = self.dark_mode;
        let active_file = self.active_file.clone();
        let open_tabs = self.open_tabs.clone();
        let visible_tree: Vec<TreeNode> = self.tree.visible_nodes().into_iter().cloned().collect();
        let selected_tree = self.tree.selected_id.clone();
        let focus = self.focus;
        let ed_scroll = self.editor_scroll.offset_y;
        let ai_scroll = self.ai_scroll.offset_y;
        let ai_msgs = self.ai_messages.clone();
        let ai_prompt_text = self.ai_prompt.text.clone();
        let active_buf = self.buffers.get(&self.active_file).cloned();
        let atlas_glyphs = backend.atlas_glyph_count();

        let mut rebuilt_hits: BTreeMap<u64, Vec<HitZone>> = BTreeMap::new();
        let mut rebuild_mono = false;
        let mut fresh_mono = DisplayList::new();

        let (plan, _) = self.render_tree.plan_and_rebuild(viewport, |id, _| {
            let node_hits = rebuilt_hits.entry(id).or_default();
            let mut dl = DisplayList::new();
            match id {
                NODE_TOOLBAR => {
                    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, 0.0, w, toolbar_h), color: pal.chrome });
                    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, toolbar_h - 1.0, w, 1.0), color: pal.border });
                    dl.push(DrawCommand::RoundedRect { rect: Rect::new(14.0, 9.0, 26.0, 26.0), radius: 7.0, color: pal.accent });
                    dl.push(DrawCommand::TextRun { origin: (21.0, 14.0), text: "A".into(), font_size: 14.0, color: rgba(1.0, 1.0, 1.0, 1.0) });
                    dl.push(DrawCommand::TextRun { origin: (48.0, 13.0), text: "Astra UI IDE".into(), font_size: 14.0, color: pal.fg });
                    dl.push(DrawCommand::RoundedRect { rect: Rect::new(164.0, 11.0, 146.0, 22.0), radius: 6.0, color: pal.accent_soft });
                    dl.push(DrawCommand::TextRun { origin: (174.0, 15.0), text: "Partial-Damage GPU".into(), font_size: 11.5, color: pal.accent });

                    let dmg_rect = Rect::new(w - 238.0, 9.0, 112.0, 26.0);
                    dl.push(DrawCommand::RoundedRect { rect: dmg_rect, radius: 7.0, color: if show_dmg { rgba(0.18, 0.65, 0.36, 0.22) } else { pal.surface } });
                    dl.push(DrawCommand::RoundedBorder { rect: dmg_rect, radius: 7.0, width: 1.0, color: if show_dmg { pal.green } else { pal.border } });
                    dl.push(DrawCommand::TextRun { origin: (dmg_rect.x + 12.0, dmg_rect.y + 5.5), text: if show_dmg { "Damage: ON" } else { "Damage: OFF" }.into(), font_size: 11.5, color: if show_dmg { pal.green } else { pal.fg } });
                    node_hits.push(HitZone { rect: dmg_rect, action: HitAction::ToggleDamageBox });

                    let theme_rect = Rect::new(w - 118.0, 9.0, 104.0, 26.0);
                    dl.push(DrawCommand::RoundedRect { rect: theme_rect, radius: 7.0, color: pal.surface });
                    dl.push(DrawCommand::RoundedBorder { rect: theme_rect, radius: 7.0, width: 1.0, color: pal.border });
                    dl.push(DrawCommand::TextRun { origin: (theme_rect.x + 14.0, theme_rect.y + 5.5), text: if dark { "Light Mode" } else { "Dark Mode" }.into(), font_size: 12.0, color: pal.fg });
                    node_hits.push(HitZone { rect: theme_rect, action: HitAction::ToggleTheme });
                }
                NODE_EXPLORER => {
                    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, body_y, sidebar_w, body_h), color: pal.panel });
                    dl.push(DrawCommand::FillRect { rect: Rect::new(sidebar_w - 1.0, body_y, 1.0, body_h), color: pal.border });
                    dl.push(DrawCommand::TextRun { origin: (14.0, body_y + 12.0), text: "EXPLORER".into(), font_size: 11.0, color: pal.muted });
                    dl.push(DrawCommand::PushClip { rect: Rect::new(0.0, body_y + 32.0, sidebar_w - 1.0, body_h - 32.0) });
                    let mut row_y = body_y + 36.0;
                    for node in &visible_tree {
                        let row_rect = Rect::new(8.0, row_y, sidebar_w - 16.0, 25.0);
                        let is_selected = selected_tree.as_deref() == Some(node.id.as_str());
                        if is_selected {
                            dl.push(DrawCommand::RoundedRect { rect: row_rect, radius: 6.0, color: pal.selection });
                        }
                        let indent = 16.0 + node.depth as f32 * 14.0;
                        let prefix = if node.is_dir { if node.expanded { "v " } else { "> " } } else { "  " };
                        dl.push(DrawCommand::TextRun {
                            origin: (indent, row_y + 4.5),
                            text: format!("{prefix}{}", node.label),
                            font_size: 12.5,
                            color: if is_selected { pal.accent } else if node.is_dir { pal.fg } else { pal.muted },
                        });
                        node_hits.push(HitZone { rect: row_rect, action: HitAction::TreeNode(node.id.clone()) });
                        row_y += 26.0;
                    }
                    dl.push(DrawCommand::PopClip);
                }
                NODE_EDITOR => {
                    rebuild_mono = true;
                    let tab_h = 34.0;
                    dl.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y, editor_w, tab_h), color: pal.chrome });
                    dl.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y + tab_h - 1.0, editor_w, 1.0), color: pal.border });
                    let mut tx = editor_x + 8.0;
                    for tab in &open_tabs {
                        let tw = (tab.len() as f32 * 8.0 + 30.0).max(86.0);
                        let tab_rect = Rect::new(tx, body_y + 5.0, tw, 24.0);
                        let active = *tab == active_file;
                        if active {
                            dl.push(DrawCommand::RoundedRect { rect: tab_rect, radius: 6.0, color: pal.bg });
                            dl.push(DrawCommand::RoundedBorder { rect: tab_rect, radius: 6.0, width: 1.0, color: pal.border });
                        }
                        dl.push(DrawCommand::TextRun { origin: (tx + 12.0, body_y + 9.0), text: tab.clone(), font_size: 12.0, color: if active { pal.fg } else { pal.muted } });
                        node_hits.push(HitZone { rect: tab_rect, action: HitAction::Tab(tab.clone()) });
                        tx += tw + 6.0;
                    }
                    let ed_rect = Rect::new(editor_x, body_y + tab_h, editor_w, body_h - tab_h);
                    node_hits.push(HitZone { rect: ed_rect, action: HitAction::FocusEditor });
                    if focus == FocusPane::Editor {
                        dl.push(DrawCommand::FillRect { rect: Rect::new(editor_x, body_y + tab_h, editor_w, 2.0), color: pal.accent });
                    }
                    fresh_mono.push(DrawCommand::PushClip { rect: ed_rect });
                    if let Some(ref buf) = active_buf {
                        let (cur_line, _) = buf.line_col();
                        let line_h = 22.0;
                        let start_y = ed_rect.y + 14.0 - ed_scroll;
                        for (i, line) in buf.text.split('\n').enumerate() {
                            let ly = start_y + i as f32 * line_h;
                            if i + 1 == cur_line && focus == FocusPane::Editor {
                                fresh_mono.push(DrawCommand::FillRect { rect: Rect::new(ed_rect.x, ly - 2.0, editor_w, line_h), color: pal.accent_soft });
                            }
                            fresh_mono.push(DrawCommand::TextRun { origin: (ed_rect.x + 14.0, ly), text: format!("{:>3}", i + 1), font_size: 12.5, color: pal.muted });
                            fresh_mono.push(DrawCommand::TextRun { origin: (ed_rect.x + 56.0, ly), text: line.to_string(), font_size: 13.0, color: pal.fg });
                        }
                    }
                    fresh_mono.push(DrawCommand::PopClip);
                }
                NODE_AI => {
                    dl.push(DrawCommand::FillRect { rect: Rect::new(ai_x, body_y, ai_w, body_h), color: pal.panel });
                    dl.push(DrawCommand::FillRect { rect: Rect::new(ai_x, body_y, 1.0, body_h), color: pal.border });
                    dl.push(DrawCommand::TextRun { origin: (ai_x + 16.0, body_y + 12.0), text: "AI ASSISTANT".into(), font_size: 11.0, color: pal.muted });
                    dl.push(DrawCommand::PushClip { rect: Rect::new(ai_x + 1.0, body_y + 32.0, ai_w - 2.0, body_h - 92.0) });
                    let mut my = body_y + 38.0 - ai_scroll;
                    for (is_user, text) in &ai_msgs {
                        let lines = wrap_chars(text, 34);
                        let ch = 16.0 + lines.len() as f32 * 18.0;
                        let card = Rect::new(ai_x + 14.0, my, ai_w - 28.0, ch);
                        dl.push(DrawCommand::Shadow { rect: card, radius: 10.0, blur: 6.0, color: rgba(0.0, 0.0, 0.0, 0.16) });
                        dl.push(DrawCommand::RoundedRect { rect: card, radius: 10.0, color: if *is_user { pal.accent_soft } else { pal.surface } });
                        dl.push(DrawCommand::RoundedBorder { rect: card, radius: 10.0, width: 1.0, color: if *is_user { pal.accent } else { pal.border } });
                        for (li, l) in lines.iter().enumerate() {
                            dl.push(DrawCommand::TextRun { origin: (card.x + 12.0, card.y + 8.0 + li as f32 * 18.0), text: l.clone(), font_size: 12.5, color: pal.fg });
                        }
                        my += ch + 10.0;
                    }
                    dl.push(DrawCommand::PopClip);
                    let prompt_rect = Rect::new(ai_x + 14.0, body_y + body_h - 50.0, ai_w - 28.0, 36.0);
                    dl.push(DrawCommand::RoundedRect { rect: prompt_rect, radius: 9.0, color: pal.surface });
                    dl.push(DrawCommand::RoundedBorder { rect: prompt_rect, radius: 9.0, width: if focus == FocusPane::AiPrompt { 1.5 } else { 1.0 }, color: if focus == FocusPane::AiPrompt { pal.accent } else { pal.border } });
                    let p_text = if ai_prompt_text.is_empty() { "Ask Astra AI (press Enter)..." } else { &ai_prompt_text };
                    dl.push(DrawCommand::TextRun { origin: (prompt_rect.x + 12.0, prompt_rect.y + 10.0), text: p_text.to_string(), font_size: 12.0, color: if ai_prompt_text.is_empty() { pal.muted } else { pal.fg } });
                    node_hits.push(HitZone { rect: prompt_rect, action: HitAction::FocusAiPrompt });
                }
                NODE_STATUS => {
                    let sy = h - status_h;
                    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, sy, w, status_h), color: pal.chrome });
                    dl.push(DrawCommand::FillRect { rect: Rect::new(0.0, sy, w, 1.0), color: pal.border });
                    let (line, col) = active_buf.as_ref().map_or((1, 1), TextInputState::line_col);
                    dl.push(DrawCommand::TextRun { origin: (14.0, sy + 6.5), text: format!("{active_file}   Ln {line}, Col {col}   UTF-8   Atlas Glyphs: {atlas_glyphs}"), font_size: 11.5, color: pal.muted });
                    dl.push(DrawCommand::TextRun { origin: (w - 172.0, sy + 6.5), text: "WAITUNTIL IDLE SLEEP".into(), font_size: 11.0, color: pal.green });
                }
                NODE_CARET_OVERLAY => {
                    if caret_vis {
                        dl.push(DrawCommand::FillRect { rect: caret_rect, color: pal.accent });
                    }
                    if show_dmg {
                        let box_r = Rect::new(caret_rect.x - 2.0, caret_rect.y - 2.0, caret_rect.width + 4.0, caret_rect.height + 4.0);
                        dl.push(DrawCommand::StrokeRect { rect: box_r, width: 1.0, color: pal.green });
                    }
                }
                _ => {}
            }
            dl
        });

        if matches!(plan, FramePlan::NoOp) {
            return;
        }
        for (node_id, zones) in rebuilt_hits {
            self.hit_zones_by_node.insert(node_id, zones);
        }
        if rebuild_mono {
            self.backdrop_mono_list = fresh_mono;
        }

        // Always compose ONLY the tiny overlay layer (6 verts = 240 bytes!).
        let overlay_list = self.render_tree.compose_layer(LayerId::OVERLAY, viewport);
        backend.begin_overlay();
        backend.submit_overlay_styled(&overlay_list, w, h, FontStyle::Sans);

        match plan {
            FramePlan::NoOp => {}
            FramePlan::OverlayPartial { damage_rects, .. } => {
                // FAST PATH: ZERO backdrop tessellation, ZERO backdrop vertex upload!
                backend.present_overlay_partial(&damage_rects);
            }
            FramePlan::FullBackdrop { .. } => {
                let backdrop_list = self.render_tree.compose_layer(LayerId::BACKDROP, viewport);
                backend.begin_backdrop();
                backend.submit_backdrop_styled(&backdrop_list, w, h, FontStyle::Sans);
                backend.submit_backdrop_styled(&self.backdrop_mono_list, w, h, FontStyle::Mono);
                backend.present_full_backdrop();
            }
        }

        // Update live telemetry in native title bar (zero GPU redraw needed!).
        if let Some(ref win) = self.window {
            let pct = if backend.stats.total_pixels > 0 {
                (backend.stats.damage_pixels as f64 / backend.stats.total_pixels as f64) * 100.0
            } else {
                0.0
            };
            win.set_title(&format!(
                "Astra UI IDE | Path: {} | Partial Hits: {} | Full: {} | Last Damage: {:.4}%",
                backend.stats.last_path,
                backend.stats.backdrop_cache_hits,
                backend.stats.full_backdrop_renders,
                pct
            ));
        }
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
            .with_title("Astra UI — Native IDE Shell Example (Partial-Damage GPU)")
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
        self.mark_backdrop_all_dirty();
        self.request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let viewport = Rect::new(0.0, 0.0, self.logical_size.0, self.logical_size.1);
        if !self.window_focused
            || self.focus != FocusPane::Editor
            || !self
                .render_tree
                .is_node_visible(NODE_CARET_OVERLAY, viewport)
        {
            // Zero idle CPU wakeups when window is unfocused, caret isn't active, or caret is clipped out.
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if now >= self.next_blink {
            self.caret_visible = !self.caret_visible;
            self.next_blink = now + BLINK_INTERVAL;
            // Mark ONLY the tiny caret overlay node dirty!
            self.refresh_caret_overlay(false);
            self.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_blink));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                self.refresh_caret_overlay(focused);
                self.request_redraw();
            }
            WindowEvent::Resized(size) => {
                if let Some(ref mut backend) = self.backend {
                    backend.on_resize(size.width, size.height);
                }
                self.logical_size = (
                    size.width as f32 / self.scale_factor as f32,
                    size.height as f32 / self.scale_factor as f32,
                );
                self.mark_backdrop_all_dirty();
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                if let Some(ref mut backend) = self.backend {
                    backend.set_scale_factor(scale_factor);
                }
                self.mark_backdrop_all_dirty();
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
                    self.render_tree.mark_paint_dirty(NODE_AI);
                } else {
                    self.editor_scroll.scroll_by(dy, 500.0, 1200.0);
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.refresh_caret_overlay(true);
                }
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor_pos;
                if let Some(zone) = self
                    .hit_zones_by_node
                    .values()
                    .flat_map(|zones| zones.iter())
                    .rev()
                    .find(|z| {
                        x >= z.rect.x
                            && x <= z.rect.x + z.rect.width
                            && y >= z.rect.y
                            && y <= z.rect.y + z.rect.height
                    })
                    .cloned()
                {
                    match zone.action {
                        HitAction::ToggleTheme => {
                            self.dark_mode = !self.dark_mode;
                            self.mark_backdrop_all_dirty();
                        }
                        HitAction::ToggleDamageBox => {
                            self.show_damage_box = !self.show_damage_box;
                            self.render_tree.mark_paint_dirty(NODE_TOOLBAR);
                            self.refresh_caret_overlay(true);
                        }
                        HitAction::FocusEditor => {
                            self.focus = FocusPane::Editor;
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_AI);
                            self.refresh_caret_overlay(true);
                        }
                        HitAction::FocusAiPrompt => {
                            self.focus = FocusPane::AiPrompt;
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_AI);
                            self.refresh_caret_overlay(false);
                        }
                        HitAction::Tab(id) => self.open_file(&id),
                        HitAction::TreeNode(id) => {
                            if self.tree.toggle_expand(&id) {
                                self.render_tree.mark_paint_dirty(NODE_EXPLORER);
                            } else {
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
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.backspace();
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                self.ai_prompt.backspace();
                                self.render_tree.mark_paint_dirty(NODE_AI);
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) {
                            b.move_left();
                        }
                        // Caret movement alone uses partial overlay path unless line changed!
                        self.render_tree.mark_paint_dirty(NODE_STATUS);
                        self.refresh_caret_overlay(true);
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) {
                            b.move_right();
                        }
                        self.render_tree.mark_paint_dirty(NODE_STATUS);
                        self.refresh_caret_overlay(true);
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Enter) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.newline();
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                let msg = self.ai_prompt.text.trim().to_string();
                                if !msg.is_empty() {
                                    self.ai_messages.push((true, msg.clone()));
                                    self.ai_messages
                                        .push((false, format!("Astra received: \"{msg}\"")));
                                    self.ai_prompt.set_text("");
                                    self.render_tree.mark_paint_dirty(NODE_AI);
                                }
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Space) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.insert_char(' ');
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                self.ai_prompt.insert_char(' ');
                                self.render_tree.mark_paint_dirty(NODE_AI);
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Character(ref s) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    for ch in s.chars() {
                                        b.insert_char(ch);
                                    }
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                for ch in s.chars() {
                                    self.ai_prompt.insert_char(ch);
                                }
                                self.render_tree.mark_paint_dirty(NODE_AI);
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
