//! Display-list building and layered GPU frame submission for `astra-ide-demo`.

use crate::palette::{rgba, StudioPalette};
use crate::syntax::{tokenize_line, TokenKind};
use crate::{
    FocusPane, HitAction, HitZone, StudioApp, CHAR_W, LINE_H, NODE_AI, NODE_CARET_OVERLAY,
    NODE_EDITOR, NODE_EXPLORER, NODE_QUICK_OPEN, NODE_STATUS, NODE_TERMINAL, NODE_TOOLBAR,
};
use astra_render::{
    BackdropMaterial, DisplayList, DrawCommand, EffectPolicy, FramePlan, LayerId, Rect,
};
use astra_text::{FontStyle, ParagraphOptions, TextOverflow, TextWrap};
use astra_widgets::TextInputState;
use std::collections::BTreeMap;
use std::time::Instant;

impl StudioApp {
    // This demo's frame builder is a flat `match id { NODE_* => paint that node }` dispatch.
    // Each arm is independent and self-contained; the cognitive-complexity heuristic counts the
    // nine sibling arms as nesting, but splitting them into helpers would thread ~25 captured
    // locals through 15-argument functions, which reads worse (and trips `too_many_arguments`).
    // The workspace-wide `cognitive_complexity = "deny"` stays in force everywhere else.
    #[allow(clippy::cognitive_complexity)]
    pub(crate) fn render_frame(&mut self) {
        let caret_rect = self.caret_rect();
        let ed_bounds = self.editor_bounds();
        let Some(ref mut backend) = self.backend else {
            return;
        };
        let (w, h) = self.size;
        let viewport = Rect::new(0.0, 0.0, w, h);
        let pal = if self.dark_mode {
            StudioPalette::dark()
        } else {
            StudioPalette::light()
        };
        backend.set_clear_color(pal.bg.r as f64, pal.bg.g as f64, pal.bg.b as f64, 1.0);

        let toolbar_h = 44.0;
        let status_h = 28.0;
        let body_y = toolbar_h;
        let body_h = (h - toolbar_h - status_h).max(160.0);
        let sidebar_w = self.sidebar_w;
        let ai_w = self.ai_w;
        let editor_x = sidebar_w;
        let editor_w = (w - sidebar_w - ai_w).max(240.0);
        let ai_x = editor_x + editor_w;
        let term_h = if self.show_terminal {
            self.terminal_h
        } else {
            0.0
        };
        let term_y = body_y + body_h - term_h;

        let active_id = self.active_file.clone();
        let active_ext = active_id
            .as_deref()
            .map_or("", |id| self.workspace.file_extension(id))
            .to_string();
        let active_buf = active_id
            .as_ref()
            .and_then(|id| self.buffers.get(id))
            .cloned();
        let visible_tree: Vec<_> = self
            .workspace
            .tree
            .visible_nodes()
            .into_iter()
            .cloned()
            .collect();
        let selected_tree = self.workspace.tree.selected_id.clone();
        let open_tabs = self.open_tabs.clone();
        let dirty_files = self.workspace.dirty_files.clone();
        let focus = self.focus;
        let show_term = self.show_terminal;
        let term_lines = self.terminal.lines.clone();
        let term_input = self.terminal.input.text.clone();
        let ai_msgs = self.ai_messages.clone();
        let ai_prompt_text = self.ai_prompt.text.clone();
        let ed_scroll = self.editor_scroll.offset_y;
        let ex_scroll = self.explorer_scroll.offset_y;
        let dark = self.dark_mode;
        let fx_quality = self.effect_quality;
        let root_name = self
            .workspace
            .root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_string();
        let caret_vis = self.caret_visible
            && self.focused
            && focus == FocusPane::Editor
            && !self.quick_open_open;
        let qo_open = self.quick_open_open;
        let qo_query = self.quick_open_query.text.clone();
        let qo_sel = self.quick_open_selected;
        let qo_hits = if qo_open {
            self.workspace.search_files(&qo_query, 10)
        } else {
            Vec::new()
        };
        let status_flash = self.status_flash.as_ref().and_then(|(m, t)| {
            if Instant::now() < *t {
                Some(m.clone())
            } else {
                None
            }
        });
        let atlas_glyphs = backend.atlas_glyph_count();

        // Pre-compute real shaped paragraph layouts so cards wrap & resize cleanly and rows truncate with "…".
        let te = backend.text_engine_mut();
        let ai_msg_layouts: Vec<_> = ai_msgs
            .iter()
            .map(|(_, text)| {
                te.layout_paragraph(
                    text,
                    FontStyle::Sans,
                    11.5,
                    ParagraphOptions {
                        max_width: (ai_w - 44.0).max(60.0),
                        wrap: TextWrap::Word,
                        overflow: TextOverflow::Ellipsis,
                        ..ParagraphOptions::default()
                    },
                )
            })
            .collect();
        let explorer_labels: Vec<String> = visible_tree
            .iter()
            .map(|node| {
                let prefix = if node.is_dir {
                    if node.expanded {
                        "v "
                    } else {
                        "> "
                    }
                } else {
                    "  "
                };
                let full = format!("{prefix}{}", node.label);
                let max_w = (sidebar_w - 24.0 - node.depth as f32 * 13.0).max(40.0);
                let laid = te.layout_paragraph(
                    &full,
                    FontStyle::Sans,
                    12.0,
                    ParagraphOptions {
                        max_width: max_w,
                        wrap: TextWrap::None,
                        overflow: TextOverflow::Ellipsis,
                        max_lines: Some(1),
                        ..ParagraphOptions::default()
                    },
                );
                laid.lines.first().map_or(full, |l| l.text.clone())
            })
            .collect();
        let qo_labels: Vec<String> = qo_hits
            .iter()
            .map(|(rel, _)| {
                let laid = te.layout_paragraph(
                    rel,
                    FontStyle::Sans,
                    12.0,
                    ParagraphOptions {
                        max_width: 476.0,
                        wrap: TextWrap::None,
                        overflow: TextOverflow::Ellipsis,
                        max_lines: Some(1),
                        ..ParagraphOptions::default()
                    },
                );
                laid.lines
                    .first()
                    .map_or_else(|| rel.clone(), |l| l.text.clone())
            })
            .collect();

        let mut rebuilt_hits: BTreeMap<u64, Vec<HitZone>> = BTreeMap::new();
        let mut rebuild_mono = false;
        let mut fresh_mono = DisplayList::new();

        let (plan, _) = self.render_tree.plan_and_rebuild(viewport, |id, _| {
            let hits = rebuilt_hits.entry(id).or_default();
            let mut dl = DisplayList::new();
            match id {
                NODE_TOOLBAR => {
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(0.0, 0.0, w, toolbar_h),
                        color: pal.chrome,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(0.0, toolbar_h - 1.0, w, 1.0),
                        color: pal.border,
                    });
                    dl.push(DrawCommand::RoundedRect {
                        rect: Rect::new(12.0, 9.0, 26.0, 26.0),
                        radius: 7.0,
                        color: pal.accent,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (20.0, 14.0),
                        text: "A".into(),
                        font_size: 14.0,
                        color: rgba(1.0, 1.0, 1.0, 1.0),
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (46.0, 13.0),
                        text: format!("Astra UI IDE  /  {root_name}"),
                        font_size: 13.0,
                        color: pal.fg,
                    });

                    let fx_btn = Rect::new(w - 434.0, 9.0, 94.0, 26.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: fx_btn,
                        radius: 7.0,
                        color: pal.accent_soft,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: fx_btn,
                        radius: 7.0,
                        width: 1.0,
                        color: pal.accent,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (fx_btn.x + 10.0, fx_btn.y + 6.0),
                        text: format!("FX: {}", fx_quality.label()),
                        font_size: 11.5,
                        color: pal.accent,
                    });
                    hits.push(HitZone {
                        rect: fx_btn,
                        action: HitAction::CycleEffectQuality,
                    });

                    let qo_btn = Rect::new(w - 332.0, 9.0, 108.0, 26.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: qo_btn,
                        radius: 7.0,
                        color: pal.surface,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: qo_btn,
                        radius: 7.0,
                        width: 1.0,
                        color: pal.border,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (qo_btn.x + 10.0, qo_btn.y + 6.0),
                        text: "Open (Cmd+P)".into(),
                        font_size: 11.5,
                        color: pal.fg,
                    });
                    hits.push(HitZone {
                        rect: qo_btn,
                        action: HitAction::ToggleQuickOpen,
                    });

                    let term_btn = Rect::new(w - 216.0, 9.0, 96.0, 26.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: term_btn,
                        radius: 7.0,
                        color: if show_term {
                            pal.accent_soft
                        } else {
                            pal.surface
                        },
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: term_btn,
                        radius: 7.0,
                        width: 1.0,
                        color: if show_term { pal.accent } else { pal.border },
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (term_btn.x + 14.0, term_btn.y + 6.0),
                        text: "Terminal".into(),
                        font_size: 11.5,
                        color: if show_term { pal.accent } else { pal.fg },
                    });
                    hits.push(HitZone {
                        rect: term_btn,
                        action: HitAction::ToggleTerminal,
                    });

                    let th_btn = Rect::new(w - 112.0, 9.0, 98.0, 26.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: th_btn,
                        radius: 7.0,
                        color: pal.surface,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: th_btn,
                        radius: 7.0,
                        width: 1.0,
                        color: pal.border,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (th_btn.x + 16.0, th_btn.y + 6.0),
                        text: if dark { "Light" } else { "Dark" }.into(),
                        font_size: 11.5,
                        color: pal.fg,
                    });
                    hits.push(HitZone {
                        rect: th_btn,
                        action: HitAction::ToggleTheme,
                    });
                }
                NODE_EXPLORER => {
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(0.0, body_y, sidebar_w, body_h),
                        color: pal.panel,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(sidebar_w - 1.0, body_y, 1.0, body_h),
                        color: pal.border,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (14.0, body_y + 11.0),
                        text: "EXPLORER".into(),
                        font_size: 11.0,
                        color: pal.muted,
                    });
                    dl.push(DrawCommand::PushClip {
                        rect: Rect::new(0.0, body_y + 30.0, sidebar_w - 1.0, body_h - 30.0),
                    });
                    let mut ry = body_y + 34.0 - ex_scroll;
                    for (node, label) in visible_tree.iter().zip(explorer_labels.iter()) {
                        if ry + 24.0 < body_y + 28.0 || ry > body_y + body_h {
                            ry += 23.0;
                            continue;
                        }
                        let rr = Rect::new(6.0, ry, sidebar_w - 14.0, 22.0);
                        let sel = selected_tree.as_deref() == Some(node.id.as_str());
                        if sel {
                            dl.push(DrawCommand::RoundedRect {
                                rect: rr,
                                radius: 5.0,
                                color: pal.selection,
                            });
                        }
                        dl.push(DrawCommand::TextRun {
                            origin: (12.0 + node.depth as f32 * 13.0, ry + 3.5),
                            text: label.clone(),
                            font_size: 12.0,
                            color: if sel {
                                pal.accent
                            } else if node.is_dir {
                                pal.fg
                            } else {
                                pal.muted
                            },
                        });
                        hits.push(HitZone {
                            rect: rr,
                            action: HitAction::TreeNode(node.id.clone()),
                        });
                        ry += 23.0;
                    }
                    dl.push(DrawCommand::PopClip);
                }
                NODE_EDITOR => {
                    rebuild_mono = true;
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(editor_x, body_y, editor_w, 34.0),
                        color: pal.chrome,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(editor_x, body_y + 33.0, editor_w, 1.0),
                        color: pal.border,
                    });
                    let mut tx = editor_x + 8.0;
                    for tab in &open_tabs {
                        let base = tab.rsplit('/').next().unwrap_or(tab);
                        let lbl = if dirty_files.contains(tab) {
                            format!("{base} *")
                        } else {
                            base.to_string()
                        };
                        let tw = (lbl.len() as f32 * 7.8 + 26.0).max(80.0);
                        let tr = Rect::new(tx, body_y + 5.0, tw, 24.0);
                        let active = active_id.as_deref() == Some(tab.as_str());
                        if active {
                            dl.push(DrawCommand::RoundedRect {
                                rect: tr,
                                radius: 6.0,
                                color: pal.bg,
                            });
                            dl.push(DrawCommand::RoundedBorder {
                                rect: tr,
                                radius: 6.0,
                                width: 1.0,
                                color: pal.border,
                            });
                        }
                        dl.push(DrawCommand::TextRun {
                            origin: (tx + 11.0, body_y + 9.0),
                            text: lbl,
                            font_size: 11.5,
                            color: if active { pal.fg } else { pal.muted },
                        });
                        hits.push(HitZone {
                            rect: tr,
                            action: HitAction::Tab(tab.clone()),
                        });
                        tx += tw + 5.0;
                    }
                    hits.push(HitZone {
                        rect: ed_bounds,
                        action: HitAction::FocusEditor,
                    });
                    if focus == FocusPane::Editor {
                        dl.push(DrawCommand::FillRect {
                            rect: Rect::new(ed_bounds.x, ed_bounds.y, ed_bounds.width, 2.0),
                            color: pal.accent,
                        });
                    }
                    fresh_mono.push(DrawCommand::PushClip { rect: ed_bounds });
                    if let Some(ref buf) = active_buf {
                        let (cur_line, _) = buf.line_col();
                        for (i, line) in buf.text.split('\n').enumerate() {
                            let ly = ed_bounds.y + 12.0 - ed_scroll + i as f32 * LINE_H;
                            if ly + LINE_H < ed_bounds.y || ly > ed_bounds.y + ed_bounds.height {
                                continue;
                            }
                            if i + 1 == cur_line && focus == FocusPane::Editor {
                                fresh_mono.push(DrawCommand::FillRect {
                                    rect: Rect::new(ed_bounds.x, ly - 2.0, ed_bounds.width, LINE_H),
                                    color: pal.accent_soft,
                                });
                            }
                            fresh_mono.push(DrawCommand::TextRun {
                                origin: (ed_bounds.x + 12.0, ly),
                                text: format!("{:>3}", i + 1),
                                font_size: 12.0,
                                color: pal.muted,
                            });
                            let mut lx = ed_bounds.x + 56.0;
                            for (tok, kind) in tokenize_line(line, &active_ext) {
                                let color = match kind {
                                    TokenKind::Plain => pal.fg,
                                    TokenKind::Keyword => pal.syntax_keyword,
                                    TokenKind::StringLit => pal.syntax_string,
                                    TokenKind::Comment => pal.syntax_comment,
                                    TokenKind::TypeName => pal.syntax_type,
                                    TokenKind::Number => pal.syntax_number,
                                    TokenKind::MacroOrAttr => pal.syntax_macro,
                                };
                                if !tok.is_empty() && tok.trim_matches(' ').is_empty() {
                                    lx += tok.len() as f32 * CHAR_W;
                                    continue;
                                }
                                fresh_mono.push(DrawCommand::TextRun {
                                    origin: (lx, ly),
                                    text: tok.to_string(),
                                    font_size: 13.0,
                                    color,
                                });
                                lx += tok.chars().count() as f32 * CHAR_W;
                            }
                        }
                    }
                    fresh_mono.push(DrawCommand::PopClip);
                }
                NODE_TERMINAL if show_term => {
                    let tr = Rect::new(editor_x, term_y, editor_w, term_h);
                    dl.push(DrawCommand::FillRect {
                        rect: tr,
                        color: pal.panel,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(tr.x, tr.y, tr.width, 1.0),
                        color: pal.border,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (tr.x + 12.0, tr.y + 8.0),
                        text: "TERMINAL".into(),
                        font_size: 10.5,
                        color: if focus == FocusPane::Terminal {
                            pal.accent
                        } else {
                            pal.muted
                        },
                    });
                    hits.push(HitZone {
                        rect: tr,
                        action: HitAction::FocusTerminal,
                    });

                    dl.push(DrawCommand::PushClip {
                        rect: Rect::new(tr.x, tr.y + 26.0, tr.width, tr.height - 58.0),
                    });
                    let max_show = ((tr.height - 62.0) / 18.0).max(1.0) as usize;
                    let start = term_lines.len().saturating_sub(max_show);
                    for (idx, line) in term_lines[start..].iter().enumerate() {
                        dl.push(DrawCommand::TextRun {
                            origin: (tr.x + 12.0, tr.y + 28.0 + idx as f32 * 18.0),
                            text: line.clone(),
                            font_size: 11.5,
                            color: pal.fg,
                        });
                    }
                    dl.push(DrawCommand::PopClip);

                    let ir = Rect::new(tr.x + 10.0, tr.y + tr.height - 30.0, tr.width - 20.0, 24.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: ir,
                        radius: 5.0,
                        color: pal.surface,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: ir,
                        radius: 5.0,
                        width: 1.0,
                        color: if focus == FocusPane::Terminal {
                            pal.accent
                        } else {
                            pal.border
                        },
                    });
                    let txt = if term_input.is_empty() {
                        "$ run shell command..."
                    } else {
                        &term_input
                    };
                    dl.push(DrawCommand::TextRun {
                        origin: (ir.x + 8.0, ir.y + 4.5),
                        text: txt.to_string(),
                        font_size: 11.5,
                        color: if term_input.is_empty() {
                            pal.muted
                        } else {
                            pal.fg
                        },
                    });
                }
                NODE_AI => {
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(ai_x, body_y, ai_w, body_h),
                        color: pal.panel,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(ai_x, body_y, 1.0, body_h),
                        color: pal.border,
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (ai_x + 14.0, body_y + 11.0),
                        text: "AI ASSISTANT".into(),
                        font_size: 11.0,
                        color: pal.muted,
                    });
                    let mut my = body_y + 36.0;
                    let ai_clip = Rect::new(
                        ai_x + 1.0,
                        body_y + 30.0,
                        ai_w - 1.0,
                        (body_h - 82.0).max(0.0),
                    );
                    dl.push(DrawCommand::PushClip { rect: ai_clip });
                    for ((is_user, _), layout) in ai_msgs.iter().zip(ai_msg_layouts.iter()) {
                        let card_h = (layout.height + 20.0).max(38.0);
                        let card = Rect::new(ai_x + 12.0, my, ai_w - 24.0, card_h);
                        dl.push(DrawCommand::Shadow {
                            rect: card,
                            radius: 9.0,
                            blur: 5.0,
                            color: rgba(0.0, 0.0, 0.0, 0.16),
                        });
                        dl.push(DrawCommand::RoundedRect {
                            rect: card,
                            radius: 9.0,
                            color: if *is_user {
                                pal.accent_soft
                            } else {
                                pal.surface
                            },
                        });
                        dl.push(DrawCommand::RoundedBorder {
                            rect: card,
                            radius: 9.0,
                            width: 1.0,
                            color: if *is_user { pal.accent } else { pal.border },
                        });
                        let content_rect = Rect::new(
                            card.x + 10.0,
                            card.y + 8.0,
                            (card.width - 20.0).max(0.0),
                            (card.height - 16.0).max(0.0),
                        );
                        dl.push(DrawCommand::PushClip { rect: content_rect });
                        for (idx, line) in layout.lines.iter().enumerate() {
                            dl.push(DrawCommand::TextRun {
                                origin: (
                                    content_rect.x,
                                    content_rect.y + 2.0 + idx as f32 * layout.line_height,
                                ),
                                text: line.text.clone(),
                                font_size: 11.5,
                                color: pal.fg,
                            });
                        }
                        dl.push(DrawCommand::PopClip);
                        my += card_h + 8.0;
                    }
                    dl.push(DrawCommand::PopClip);
                    let pr = Rect::new(ai_x + 12.0, body_y + body_h - 46.0, ai_w - 24.0, 34.0);
                    dl.push(DrawCommand::RoundedRect {
                        rect: pr,
                        radius: 8.0,
                        color: pal.surface,
                    });
                    dl.push(DrawCommand::RoundedBorder {
                        rect: pr,
                        radius: 8.0,
                        width: 1.0,
                        color: if focus == FocusPane::AiPrompt {
                            pal.accent
                        } else {
                            pal.border
                        },
                    });
                    let p_txt = if ai_prompt_text.is_empty() {
                        "Ask Astra AI..."
                    } else {
                        &ai_prompt_text
                    };
                    let pr_clip = Rect::new(
                        pr.x + 8.0,
                        pr.y + 4.0,
                        (pr.width - 16.0).max(0.0),
                        (pr.height - 8.0).max(0.0),
                    );
                    dl.push(DrawCommand::PushClip { rect: pr_clip });
                    dl.push(DrawCommand::TextRun {
                        origin: (pr.x + 10.0, pr.y + 9.0),
                        text: p_txt.to_string(),
                        font_size: 11.5,
                        color: if ai_prompt_text.is_empty() {
                            pal.muted
                        } else {
                            pal.fg
                        },
                    });
                    dl.push(DrawCommand::PopClip);
                    hits.push(HitZone {
                        rect: pr,
                        action: HitAction::FocusAiPrompt,
                    });
                }
                NODE_STATUS => {
                    let sy = h - status_h;
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(0.0, sy, w, status_h),
                        color: pal.chrome,
                    });
                    dl.push(DrawCommand::FillRect {
                        rect: Rect::new(0.0, sy, w, 1.0),
                        color: pal.border,
                    });
                    let (line, col) = active_buf.as_ref().map_or((1, 1), TextInputState::line_col);
                    let label = status_flash.clone().unwrap_or_else(|| {
                        format!(
                            "{}   Ln {line}, Col {col}   Atlas: {atlas_glyphs}",
                            active_id.as_deref().unwrap_or("No file")
                        )
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (14.0, sy + 6.5),
                        text: label,
                        font_size: 11.5,
                        color: if status_flash.is_some() {
                            pal.amber
                        } else {
                            pal.muted
                        },
                    });
                    dl.push(DrawCommand::TextRun {
                        origin: (w - 154.0, sy + 6.5),
                        text: "ASTRA + METAL LIVE".into(),
                        font_size: 11.0,
                        color: pal.green,
                    });
                }
                NODE_CARET_OVERLAY => {
                    if caret_vis {
                        dl.push(DrawCommand::FillRect {
                            rect: caret_rect,
                            color: pal.accent,
                        });
                    }
                }
                NODE_QUICK_OPEN if qo_open => {
                    let mw = 520.0;
                    let mx = (w - mw) * 0.5;
                    let mr = Rect::new(mx, 86.0, mw, 360.0);
                    let shadow_col = if dark {
                        rgba(0.0, 0.0, 0.0, 0.42)
                    } else {
                        rgba(0.05, 0.08, 0.14, 0.16)
                    };
                    dl.push(DrawCommand::Shadow {
                        rect: mr,
                        radius: 14.0,
                        blur: 14.0,
                        color: shadow_col,
                    });
                    let glass_tint = if dark {
                        rgba(0.09, 0.105, 0.135, 0.46)
                    } else {
                        rgba(0.99, 0.995, 1.0, 0.62)
                    };
                    dl.push(DrawCommand::BackdropSurface {
                        rect: mr,
                        radius: 14.0,
                        material: BackdropMaterial::LiquidGlass {
                            tint: glass_tint,
                            blur_radius: 18.0,
                            refraction: 14.0,
                            dispersion: 1.6,
                            rim_light: 0.72,
                            thickness: 22.0,
                            saturation: 1.28,
                        },
                        policy: EffectPolicy::FollowGlobal,
                    });
                    let inp = Rect::new(mx + 12.0, 98.0, mw - 24.0, 32.0);
                    let inp_col = if dark {
                        rgba(pal.surface.r, pal.surface.g, pal.surface.b, 0.65)
                    } else {
                        rgba(1.0, 1.0, 1.0, 0.78)
                    };
                    dl.push(DrawCommand::RoundedRect {
                        rect: inp,
                        radius: 7.0,
                        color: inp_col,
                    });
                    let q_txt = if qo_query.is_empty() {
                        "Type file name to open..."
                    } else {
                        &qo_query
                    };
                    dl.push(DrawCommand::TextRun {
                        origin: (inp.x + 10.0, inp.y + 8.0),
                        text: q_txt.to_string(),
                        font_size: 12.5,
                        color: if qo_query.is_empty() {
                            pal.muted
                        } else {
                            pal.fg
                        },
                    });
                    for (idx, ((rel, _), label)) in qo_hits.iter().zip(qo_labels.iter()).enumerate()
                    {
                        let rr = Rect::new(mx + 12.0, 140.0 + idx as f32 * 29.0, mw - 24.0, 26.0);
                        if idx == qo_sel {
                            dl.push(DrawCommand::RoundedRect {
                                rect: rr,
                                radius: 6.0,
                                color: pal.selection,
                            });
                        }
                        dl.push(DrawCommand::TextRun {
                            origin: (rr.x + 10.0, rr.y + 5.5),
                            text: label.clone(),
                            font_size: 12.0,
                            color: if idx == qo_sel { pal.accent } else { pal.fg },
                        });
                        hits.push(HitZone {
                            rect: rr,
                            action: HitAction::QuickOpenItem(rel.clone()),
                        });
                    }
                }
                _ => {}
            }
            dl
        });

        for (nid, zones) in rebuilt_hits {
            self.hit_zones_by_node.insert(nid, zones);
        }
        if rebuild_mono {
            self.mono_list = fresh_mono;
        }
        if matches!(plan, FramePlan::NoOp) {
            return;
        }

        let overlay = self.render_tree.compose_layer(LayerId::OVERLAY, viewport);
        backend.begin_overlay();
        backend.submit_overlay_styled(&overlay, w, h, FontStyle::Sans);

        match plan {
            FramePlan::NoOp => {}
            FramePlan::OverlayPartial { damage_rects, .. } => {
                backend.present_overlay_partial(&damage_rects);
            }
            FramePlan::FullBackdrop { .. } => {
                let backdrop = self.render_tree.compose_layer(LayerId::BACKDROP, viewport);
                backend.begin_backdrop();
                backend.submit_backdrop_styled(&backdrop, w, h, FontStyle::Sans);
                backend.submit_backdrop_styled(&self.mono_list, w, h, FontStyle::Mono);
                backend.present_full_backdrop();
            }
        }

        if let Some(ref win) = self.window {
            let pct = if backend.stats.total_pixels > 0 {
                (backend.stats.damage_pixels as f64 / backend.stats.total_pixels as f64) * 100.0
            } else {
                0.0
            };
            win.set_title(&format!(
                "Astra UI IDE Demo | {} | Partial: {} | Full: {} | Damage: {:.4}%",
                backend.stats.last_path,
                backend.stats.backdrop_cache_hits,
                backend.stats.full_backdrop_renders,
                pct
            ));
        }
    }
}
