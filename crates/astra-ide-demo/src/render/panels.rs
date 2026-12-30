//! Painting and hit regions for independently invalidated IDE panels.
use super::*;

pub(super) struct Panels<'a> {
    pub dl: &'a mut DisplayList,
    pub hits: &'a mut Vec<HitZone>,
    pub pal: StudioPalette,
}

impl Panels<'_> {
    pub(super) fn toolbar(
        self,
        bounds: Rect,
        root_name: &str,
        fx_quality: astra_render::EffectQuality,
        show_term: bool,
        dark: bool,
    ) {
        let Self { dl, hits, pal } = self;
        let (w, toolbar_h) = (bounds.width, bounds.height);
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

    pub(super) fn terminal(
        self,
        tr: Rect,
        focus: FocusPane,
        term_lines: &[String],
        term_input: &str,
    ) {
        let Self { dl, hits, pal } = self;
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
            term_input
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

    pub(super) fn assistant(
        self,
        bounds: Rect,
        focus: FocusPane,
        ai_msgs: &[(bool, String)],
        ai_msg_layouts: &[astra_text::TextLayout],
        ai_prompt_text: &str,
    ) {
        let Self { dl, hits, pal } = self;
        let (ai_x, body_y, ai_w, body_h) = (bounds.x, bounds.y, bounds.width, bounds.height);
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
            ai_prompt_text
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

    pub(super) fn quick_open(
        self,
        w: f32,
        dark: bool,
        qo_query: &str,
        qo_sel: usize,
        qo_hits: &[(String, String)],
        qo_labels: &[String],
    ) {
        let Self { dl, hits, pal } = self;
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
            qo_query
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
        for (idx, ((rel, _), label)) in qo_hits.iter().zip(qo_labels.iter()).enumerate() {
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
}
