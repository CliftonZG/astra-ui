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
}

#[path = "studio_shell/render.rs"]
mod render;
#[path = "studio_shell/events.rs"]
mod events;

fn main() {
    let event_loop = EventLoop::new().expect("create event loop");
    let mut app = StudioShellApp::new();
    event_loop.run_app(&mut app).expect("run event loop");
}
