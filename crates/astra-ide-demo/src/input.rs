//! Pointer, wheel, splitter, and keyboard input dispatch for `astra-ide-demo`.

use crate::workspace::{move_cursor_vertical, set_cursor_line_col};
use crate::{
    DragSplitter, FocusPane, HitAction, StudioApp, CHAR_W, LINE_H, NODE_AI, NODE_EDITOR,
    NODE_EXPLORER, NODE_QUICK_OPEN, NODE_STATUS, NODE_TERMINAL,
};
use winit::event::{KeyEvent, MouseScrollDelta};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};

impl StudioApp {
    pub(crate) fn handle_wheel(&mut self, delta: MouseScrollDelta) {
        let dy = match delta {
            MouseScrollDelta::LineDelta(_, y) => -y * 28.0,
            MouseScrollDelta::PixelDelta(p) => -(p.y as f32) / self.scale_factor as f32,
        };
        if self.cursor_pos.0 < self.sidebar_w {
            self.explorer_scroll.scroll_by(
                dy,
                600.0,
                self.workspace.tree.visible_nodes().len() as f32 * 23.0 + 100.0,
            );
            self.render_tree.mark_paint_dirty(NODE_EXPLORER);
        } else {
            let lines = self
                .active_file
                .as_ref()
                .and_then(|id| self.buffers.get(id))
                .map_or(1, |b| b.text.split('\n').count());
            self.editor_scroll.scroll_by(
                dy,
                self.editor_bounds().height,
                lines as f32 * LINE_H + 80.0,
            );
            self.render_tree.mark_paint_dirty(NODE_EDITOR);
            self.refresh_caret(true);
        }
        self.request_redraw();
    }

    pub(crate) fn handle_left_press(&mut self) {
        let (x, y) = self.cursor_pos;
        if (x - self.sidebar_w).abs() <= 5.0 {
            self.dragging_splitter = Some(DragSplitter::LeftSidebar);
            return;
        }
        if (x - (self.size.0 - self.ai_w)).abs() <= 5.0 {
            self.dragging_splitter = Some(DragSplitter::RightAi);
            return;
        }
        let Some(zone) = self
            .hit_zones_by_node
            .values()
            .flat_map(|v| v.iter())
            .rev()
            .find(|z| {
                x >= z.rect.x
                    && x <= z.rect.x + z.rect.width
                    && y >= z.rect.y
                    && y <= z.rect.y + z.rect.height
            })
            .cloned()
        else {
            return;
        };
        match zone.action {
            HitAction::ToggleTheme => {
                self.dark_mode = !self.dark_mode;
                self.mark_all_backdrop_dirty();
            }
            HitAction::CycleEffectQuality => self.cycle_effect_quality(),
            HitAction::ToggleTerminal => {
                self.show_terminal = !self.show_terminal;
                self.mark_all_backdrop_dirty();
            }
            HitAction::ToggleQuickOpen => self.toggle_quick_open(),
            HitAction::QuickOpenItem(id) => {
                self.toggle_quick_open();
                self.open_file(&id);
            }
            HitAction::Tab(id) => self.open_file(&id),
            HitAction::TreeNode(id) => {
                if self.workspace.tree.toggle_expand(&id) {
                    self.render_tree.mark_paint_dirty(NODE_EXPLORER);
                } else {
                    self.open_file(&id);
                }
            }
            HitAction::FocusTerminal => {
                self.focus = FocusPane::Terminal;
                self.render_tree.mark_paint_dirty(NODE_TERMINAL);
                self.refresh_caret(false);
            }
            HitAction::FocusAiPrompt => {
                self.focus = FocusPane::AiPrompt;
                self.render_tree.mark_paint_dirty(NODE_AI);
                self.refresh_caret(false);
            }
            HitAction::FocusEditor => {
                self.focus = FocusPane::Editor;
                let ed = self.editor_bounds();
                let line = (((y - ed.y - 12.0 + self.editor_scroll.offset_y) / LINE_H)
                    .floor()
                    .max(0.0) as usize)
                    + 1;
                let col = (((x - ed.x - 56.0) / CHAR_W).round().max(0.0) as usize) + 1;
                if let Some(id) = self.active_file.clone() {
                    if let Some(buf) = self.buffers.get_mut(&id) {
                        set_cursor_line_col(buf, line, col);
                    }
                }
                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                self.render_tree.mark_paint_dirty(NODE_STATUS);
                self.refresh_caret(true);
            }
        }
        self.request_redraw();
    }

    pub(crate) fn handle_key_press(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let cmd = self.modifiers.state().super_key() || self.modifiers.state().control_key();
        if cmd {
            if let Key::Character(ref s) = event.logical_key {
                match s.as_str() {
                    "p" | "P" => {
                        self.toggle_quick_open();
                        self.request_redraw();
                        return;
                    }
                    "s" | "S" => {
                        self.save_active();
                        self.request_redraw();
                        return;
                    }
                    "j" | "J" => {
                        self.show_terminal = !self.show_terminal;
                        self.mark_all_backdrop_dirty();
                        self.request_redraw();
                        return;
                    }
                    "g" | "G" => {
                        self.cycle_effect_quality();
                        self.request_redraw();
                        return;
                    }
                    _ => {}
                }
            }
        }
        match event.logical_key {
            Key::Named(NamedKey::Escape) => {
                if self.quick_open_open {
                    self.toggle_quick_open();
                    self.request_redraw();
                } else {
                    event_loop.exit();
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                if self.quick_open_open {
                    self.quick_open_selected = self.quick_open_selected.saturating_sub(1);
                    self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
                } else if self.focus == FocusPane::Editor {
                    if let Some(b) = self
                        .active_file
                        .as_ref()
                        .and_then(|id| self.buffers.get_mut(id))
                    {
                        move_cursor_vertical(b, -1);
                    }
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.render_tree.mark_paint_dirty(NODE_STATUS);
                    self.refresh_caret(true);
                }
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowDown) => {
                if self.quick_open_open {
                    let max = self
                        .workspace
                        .search_files(&self.quick_open_query.text, 10)
                        .len()
                        .saturating_sub(1);
                    self.quick_open_selected = (self.quick_open_selected + 1).min(max);
                    self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
                } else if self.focus == FocusPane::Editor {
                    if let Some(b) = self
                        .active_file
                        .as_ref()
                        .and_then(|id| self.buffers.get_mut(id))
                    {
                        move_cursor_vertical(b, 1);
                    }
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.render_tree.mark_paint_dirty(NODE_STATUS);
                    self.refresh_caret(true);
                }
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowLeft) if self.focus == FocusPane::Editor => {
                if let Some(b) = self
                    .active_file
                    .as_ref()
                    .and_then(|id| self.buffers.get_mut(id))
                {
                    b.move_left();
                }
                self.render_tree.mark_paint_dirty(NODE_STATUS);
                self.refresh_caret(true);
                self.request_redraw();
            }
            Key::Named(NamedKey::ArrowRight) if self.focus == FocusPane::Editor => {
                if let Some(b) = self
                    .active_file
                    .as_ref()
                    .and_then(|id| self.buffers.get_mut(id))
                {
                    b.move_right();
                }
                self.render_tree.mark_paint_dirty(NODE_STATUS);
                self.refresh_caret(true);
                self.request_redraw();
            }
            Key::Named(NamedKey::Tab) if self.focus == FocusPane::Editor => {
                if let Some(id) = self.active_file.clone() {
                    if let Some(b) = self.buffers.get_mut(&id) {
                        for _ in 0..4 {
                            b.insert_char(' ');
                        }
                    }
                    self.workspace.dirty_files.insert(id);
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.refresh_caret(true);
                    self.request_redraw();
                }
            }
            Key::Named(NamedKey::Backspace) => {
                match self.focus {
                    FocusPane::Editor => {
                        if let Some(id) = self.active_file.clone() {
                            if let Some(b) = self.buffers.get_mut(&id) {
                                b.backspace();
                            }
                            self.workspace.dirty_files.insert(id);
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_STATUS);
                            self.refresh_caret(true);
                        }
                    }
                    FocusPane::Terminal => {
                        self.terminal.input.backspace();
                        self.render_tree.mark_paint_dirty(NODE_TERMINAL);
                    }
                    FocusPane::AiPrompt => {
                        self.ai_prompt.backspace();
                        self.render_tree.mark_paint_dirty(NODE_AI);
                    }
                    FocusPane::QuickOpen => {
                        self.quick_open_query.backspace();
                        self.quick_open_selected = 0;
                        self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
                    }
                }
                self.request_redraw();
            }
            Key::Named(NamedKey::Enter) => {
                match self.focus {
                    FocusPane::Editor => {
                        if let Some(id) = self.active_file.clone() {
                            if let Some(b) = self.buffers.get_mut(&id) {
                                b.newline();
                            }
                            self.workspace.dirty_files.insert(id);
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_STATUS);
                            self.refresh_caret(true);
                        }
                    }
                    FocusPane::Terminal => {
                        let cmd = self.terminal.input.text.clone();
                        self.terminal.input.set_text("");
                        self.terminal.run_command(&cmd);
                        self.render_tree.mark_paint_dirty(NODE_TERMINAL);
                    }
                    FocusPane::AiPrompt => {
                        let msg = self.ai_prompt.text.trim().to_string();
                        if !msg.is_empty() {
                            self.ai_messages.push((true, msg.clone()));
                            self.ai_messages.push((false, format!("Queued: {msg}")));
                            self.ai_prompt.set_text("");
                            self.render_tree.mark_paint_dirty(NODE_AI);
                        }
                    }
                    FocusPane::QuickOpen => {
                        if let Some((id, _)) = self
                            .workspace
                            .search_files(&self.quick_open_query.text, 10)
                            .get(self.quick_open_selected)
                            .cloned()
                        {
                            self.toggle_quick_open();
                            self.open_file(&id);
                        }
                    }
                }
                self.request_redraw();
            }
            Key::Named(NamedKey::Space) => self.insert_text(" "),
            Key::Character(ref s) => self.insert_text(s),
            _ => {}
        }
    }

    fn insert_text(&mut self, s: &str) {
        match self.focus {
            FocusPane::Editor => {
                if let Some(id) = self.active_file.clone() {
                    if let Some(b) = self.buffers.get_mut(&id) {
                        for ch in s.chars() {
                            b.insert_char(ch);
                        }
                    }
                    self.workspace.dirty_files.insert(id);
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.render_tree.mark_paint_dirty(NODE_STATUS);
                    self.refresh_caret(true);
                }
            }
            FocusPane::Terminal => {
                for ch in s.chars() {
                    self.terminal.input.insert_char(ch);
                }
                self.render_tree.mark_paint_dirty(NODE_TERMINAL);
            }
            FocusPane::AiPrompt => {
                for ch in s.chars() {
                    self.ai_prompt.insert_char(ch);
                }
                self.render_tree.mark_paint_dirty(NODE_AI);
            }
            FocusPane::QuickOpen => {
                for ch in s.chars() {
                    self.quick_open_query.insert_char(ch);
                }
                self.quick_open_selected = 0;
                self.render_tree.mark_paint_dirty(NODE_QUICK_OPEN);
            }
        }
        self.request_redraw();
    }
}
