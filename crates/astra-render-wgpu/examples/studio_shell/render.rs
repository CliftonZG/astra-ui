use super::*;

impl StudioShellApp {
    pub(super) fn render_frame(&mut self) {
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
