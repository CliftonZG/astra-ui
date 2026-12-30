//! Native Rust IDE demo built with Astra UI and wgpu.
//!
//! Usage:
//! `cargo run -p astra-ide-demo -- /path/to/workspace`

mod input;
mod palette;
mod render;
mod syntax;
mod terminal;
mod workspace;

use astra_render::{DisplayList, EffectQuality, LayerId, Rect, RenderBackend, RenderTree};
use astra_render_wgpu::WgpuBackend;
use astra_widgets::{ScrollState, TextInputState};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use terminal::TerminalPane;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Modifiers, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use workspace::DiskWorkspace;

pub(crate) const BLINK_INTERVAL: Duration = Duration::from_millis(530);
pub(crate) const NODE_TOOLBAR: u64 = 1;
pub(crate) const NODE_EXPLORER: u64 = 2;
pub(crate) const NODE_EDITOR: u64 = 3;
pub(crate) const NODE_TERMINAL: u64 = 4;
pub(crate) const NODE_AI: u64 = 5;
pub(crate) const NODE_STATUS: u64 = 6;
pub(crate) const NODE_CARET_OVERLAY: u64 = 100;
pub(crate) const NODE_QUICK_OPEN: u64 = 101;
pub(crate) const LINE_H: f32 = 21.0;
pub(crate) const CHAR_W: f32 = 7.8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusPane {
    Editor,
    Terminal,
    AiPrompt,
    QuickOpen,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DragSplitter {
    LeftSidebar,
    RightAi,
}

#[derive(Clone)]
pub(crate) struct HitZone {
    pub(crate) rect: Rect,
    pub(crate) action: HitAction,
}

#[derive(Clone)]
pub(crate) enum HitAction {
    TreeNode(String),
    Tab(String),
    ToggleTheme,
    CycleEffectQuality,
    ToggleTerminal,
    ToggleQuickOpen,
    FocusEditor,
    FocusTerminal,
    FocusAiPrompt,
    QuickOpenItem(String),
}

pub(crate) struct StudioApp {
    pub(crate) window: Option<Arc<Window>>,
    pub(crate) backend: Option<WgpuBackend>,
    pub(crate) size: (f32, f32),
    pub(crate) scale_factor: f64,
    pub(crate) modifiers: Modifiers,
    pub(crate) dark_mode: bool,
    pub(crate) effect_quality: EffectQuality,
    pub(crate) focused: bool,
    pub(crate) show_terminal: bool,
    pub(crate) quick_open_open: bool,
    pub(crate) quick_open_query: TextInputState,
    pub(crate) quick_open_selected: usize,
    pub(crate) focus: FocusPane,
    pub(crate) cursor_pos: (f32, f32),
    pub(crate) sidebar_w: f32,
    pub(crate) ai_w: f32,
    pub(crate) terminal_h: f32,
    pub(crate) dragging_splitter: Option<DragSplitter>,
    pub(crate) hit_zones_by_node: BTreeMap<u64, Vec<HitZone>>,
    pub(crate) status_flash: Option<(String, Instant)>,

    pub(crate) caret_visible: bool,
    pub(crate) next_blink: Instant,

    pub(crate) render_tree: RenderTree,
    pub(crate) mono_list: DisplayList,
    pub(crate) workspace: DiskWorkspace,
    pub(crate) open_tabs: Vec<String>,
    pub(crate) active_file: Option<String>,
    pub(crate) buffers: BTreeMap<String, TextInputState>,
    pub(crate) editor_scroll: ScrollState,
    pub(crate) explorer_scroll: ScrollState,
    pub(crate) terminal: TerminalPane,
    pub(crate) ai_prompt: TextInputState,
    pub(crate) ai_messages: Vec<(bool, String)>,
}

impl StudioApp {
    fn new(root: PathBuf) -> Self {
        let workspace = DiskWorkspace::open(root.clone());
        let first_file = workspace
            .searchable_files
            .iter()
            .find(|(rel, _)| {
                rel.ends_with("README.md") || rel.ends_with("Cargo.toml") || rel.ends_with(".rs")
            })
            .or_else(|| workspace.searchable_files.first())
            .map(|(rel, _)| rel.clone());

        let mut buffers = BTreeMap::new();
        let mut open_tabs = Vec::new();
        if let Some(ref fid) = first_file {
            if let Ok(content) = workspace.load_file(fid) {
                buffers.insert(fid.clone(), TextInputState::new(content));
                open_tabs.push(fid.clone());
            }
        }

        let full = Rect::new(0.0, 0.0, 1360.0, 860.0);
        let mut render_tree = RenderTree::new();
        for id in [
            NODE_TOOLBAR,
            NODE_EXPLORER,
            NODE_EDITOR,
            NODE_TERMINAL,
            NODE_AI,
            NODE_STATUS,
        ] {
            render_tree.insert_on_layer(id, LayerId::BACKDROP, full, None);
        }
        render_tree.insert_on_layer(
            NODE_CARET_OVERLAY,
            LayerId::OVERLAY,
            Rect::new(300.0, 92.0, 2.0, 17.0),
            None,
        );
        render_tree.insert_on_layer(
            NODE_QUICK_OPEN,
            LayerId::OVERLAY,
            Rect::new(0.0, 0.0, 0.0, 0.0),
            None,
        );
        render_tree.set_backdrop_sample_radius(NODE_QUICK_OPEN, 24.0);

        let mut app = Self {
            window: None,
            backend: None,
            size: (1360.0, 860.0),
            scale_factor: 2.0,
            modifiers: Modifiers::default(),
            dark_mode: true,
            effect_quality: EffectQuality::Ultra,
            focused: true,
            show_terminal: true,
            quick_open_open: false,
            quick_open_query: TextInputState::new(""),
            quick_open_selected: 0,
            focus: FocusPane::Editor,
            cursor_pos: (0.0, 0.0),
            sidebar_w: 256.0,
            ai_w: 320.0,
            terminal_h: 190.0,
            dragging_splitter: None,
            hit_zones_by_node: BTreeMap::new(),
            status_flash: None,
            caret_visible: true,
            next_blink: Instant::now() + BLINK_INTERVAL,
            render_tree,
            mono_list: DisplayList::new(),
            workspace,
            open_tabs,
            active_file: first_file.clone(),
            buffers,
            editor_scroll: ScrollState::new(),
            explorer_scroll: ScrollState::new(),
            terminal: TerminalPane::new(root),
            ai_prompt: TextInputState::new(""),
            ai_messages: vec![
                (
                    false,
                    "Workspace loaded. Press Ctrl+P or Cmd+P to open a file.".into(),
                ),
                (
                    false,
                    "Shortcuts: Cmd+P Quick Open, Cmd+S Save, Cmd+J Terminal.".into(),
                ),
            ],
        };
        if let Some(ref fid) = first_file {
            app.workspace.tree.select(fid.clone());
        }
        app
    }

    pub(crate) fn editor_bounds(&self) -> Rect {
        let toolbar_h = 44.0;
        let status_h = 28.0;
        let term_h = if self.show_terminal {
            self.terminal_h
        } else {
            0.0
        };
        let body_h = (self.size.1 - toolbar_h - status_h).max(160.0);
        let ed_w = (self.size.0 - self.sidebar_w - self.ai_w).max(240.0);
        Rect::new(
            self.sidebar_w,
            toolbar_h + 34.0,
            ed_w,
            (body_h - 34.0 - term_h).max(80.0),
        )
    }

    pub(crate) fn caret_rect(&self) -> Rect {
        let ed = self.editor_bounds();
        let (line, col) = self
            .active_file
            .as_ref()
            .and_then(|id| self.buffers.get(id))
            .map_or((1, 1), TextInputState::line_col);
        let cx = ed.x + 56.0 + (col.saturating_sub(1) as f32) * CHAR_W;
        let cy =
            ed.y + 12.0 - self.editor_scroll.offset_y + (line.saturating_sub(1) as f32) * LINE_H;
        Rect::new(cx, cy, 2.0, 17.0)
    }

    pub(crate) fn mark_all_backdrop_dirty(&mut self) {
        for id in [
            NODE_TOOLBAR,
            NODE_EXPLORER,
            NODE_EDITOR,
            NODE_TERMINAL,
            NODE_AI,
            NODE_STATUS,
        ] {
            self.render_tree.mark_paint_dirty(id);
        }
        self.refresh_caret(true);
    }

    pub(crate) fn refresh_caret(&mut self, force_visible: bool) {
        if force_visible {
            self.caret_visible = true;
            self.next_blink = Instant::now() + BLINK_INTERVAL;
        }
        let cr = self.caret_rect();
        self.render_tree
            .set_clip_rect(NODE_CARET_OVERLAY, Some(self.editor_bounds()));
        self.render_tree.update_bounds(
            NODE_CARET_OVERLAY,
            Rect::new(cr.x - 2.0, cr.y - 2.0, cr.width + 4.0, cr.height + 4.0),
        );
    }

    pub(crate) fn open_file(&mut self, id: &str) {
        if !self.buffers.contains_key(id) {
            let content = self.workspace.load_file(id).unwrap_or_else(|e| e);
            self.buffers
                .insert(id.to_string(), TextInputState::new(content));
        }
        if !self.open_tabs.iter().any(|t| t == id) {
            self.open_tabs.push(id.to_string());
        }
        self.active_file = Some(id.to_string());
        self.workspace.tree.select(id.to_string());
        self.editor_scroll.offset_y = 0.0;
        self.focus = FocusPane::Editor;
        self.render_tree.mark_paint_dirty(NODE_EXPLORER);
        self.render_tree.mark_paint_dirty(NODE_EDITOR);
        self.render_tree.mark_paint_dirty(NODE_STATUS);
        self.refresh_caret(true);
    }

    pub(crate) fn save_active(&mut self) {
        let Some(id) = self.active_file.clone() else {
            return;
        };
        let Some(content) = self.buffers.get(&id).map(|b| b.text.clone()) else {
            return;
        };
        match self.workspace.save_file(&id, &content) {
            Ok(()) => {
                self.status_flash = Some((
                    format!("Saved {}", self.workspace.display_name(&id)),
                    Instant::now() + Duration::from_secs(2),
                ))
            }
            Err(e) => self.status_flash = Some((e, Instant::now() + Duration::from_secs(3))),
        }
        self.render_tree.mark_paint_dirty(NODE_EDITOR);
        self.render_tree.mark_paint_dirty(NODE_STATUS);
    }

    pub(crate) fn toggle_quick_open(&mut self) {
        self.quick_open_open = !self.quick_open_open;
        self.quick_open_selected = 0;
        if self.quick_open_open {
            self.quick_open_query.set_text("");
            self.focus = FocusPane::QuickOpen;
            let mw = 520.0;
            let mx = (self.size.0 - mw) * 0.5;
            self.render_tree.update_bounds(
                NODE_QUICK_OPEN,
                Rect::new(mx - 12.0, 74.0, mw + 24.0, 396.0),
            );
        } else {
            self.focus = FocusPane::Editor;
            self.render_tree
                .update_bounds(NODE_QUICK_OPEN, Rect::new(0.0, 0.0, 0.0, 0.0));
        }
        self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
        self.refresh_caret(!self.quick_open_open);
    }

    pub(crate) fn cycle_effect_quality(&mut self) {
        self.effect_quality = self.effect_quality.cycle();
        if let Some(ref mut b) = self.backend {
            b.set_effect_quality(self.effect_quality);
        }
        self.mark_all_backdrop_dirty();
        self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
    }

    pub(crate) fn request_redraw(&self) {
        if let Some(ref w) = self.window {
            w.request_redraw();
        }
    }
}

impl ApplicationHandler for StudioApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Astra UI — IDE Demo")
            .with_inner_size(winit::dpi::LogicalSize::new(1360.0, 860.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("window"));
        self.scale_factor = window.scale_factor();
        let phys = window.inner_size();
        self.size = (
            phys.width as f32 / self.scale_factor as f32,
            phys.height as f32 / self.scale_factor as f32,
        );
        let backend = WgpuBackend::new(Arc::clone(&window)).expect("wgpu");
        self.window = Some(window);
        self.backend = Some(backend);
        self.mark_all_backdrop_dirty();
        self.request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.terminal.poll() {
            self.render_tree.mark_paint_dirty(NODE_TERMINAL);
            self.request_redraw();
        }
        let viewport = Rect::new(0.0, 0.0, self.size.0, self.size.1);
        if !self.focused
            || self.focus != FocusPane::Editor
            || self.quick_open_open
            || !self
                .render_tree
                .is_node_visible(NODE_CARET_OVERLAY, viewport)
        {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if now >= self.next_blink {
            self.caret_visible = !self.caret_visible;
            self.next_blink = now + BLINK_INTERVAL;
            self.refresh_caret(false);
            self.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_blink));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m,
            WindowEvent::Focused(f) => {
                self.focused = f;
                self.refresh_caret(f);
                self.request_redraw();
            }
            WindowEvent::Resized(sz) => {
                if let Some(ref mut b) = self.backend {
                    b.on_resize(sz.width, sz.height);
                }
                self.size = (
                    sz.width as f32 / self.scale_factor as f32,
                    sz.height as f32 / self.scale_factor as f32,
                );
                self.mark_all_backdrop_dirty();
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let x = position.x as f32 / self.scale_factor as f32;
                let y = position.y as f32 / self.scale_factor as f32;
                self.cursor_pos = (x, y);
                if let Some(split) = self.dragging_splitter {
                    match split {
                        DragSplitter::LeftSidebar => self.sidebar_w = x.clamp(160.0, 440.0),
                        DragSplitter::RightAi => self.ai_w = (self.size.0 - x).clamp(220.0, 520.0),
                    }
                    self.mark_all_backdrop_dirty();
                    self.request_redraw();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging_splitter = None;
            }
            WindowEvent::MouseWheel { delta, .. } => self.handle_wheel(delta),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.handle_left_press(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.handle_key_press(&event, event_loop)
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = StudioApp::new(root);
    event_loop.run_app(&mut app).expect("run loop");
}
