use super::*;

fn measure_node(node: &ViewNode) -> (f32, f32) {
    let pad = node.modifiers.padding.unwrap_or(0.0);
    let fs = node.modifiers.font_size.unwrap_or(14.0);
    match node.kind.as_str() {
        "VStack" => {
            let mut w = 0.0_f32;
            let mut h = 0.0_f32;
            for (i, c) in node.children.iter().enumerate() {
                let (cw, ch) = measure_node(c);
                w = w.max(cw);
                h += ch + if i > 0 { node.spacing } else { 0.0 };
            }
            (w + pad * 2.0, h + pad * 2.0)
        }
        "HStack" => {
            let mut w = 0.0_f32;
            let mut h = 0.0_f32;
            for (i, c) in node.children.iter().enumerate() {
                let (cw, ch) = measure_node(c);
                w += cw + if i > 0 { node.spacing } else { 0.0 };
                h = h.max(ch);
            }
            (w + pad * 2.0, h + pad * 2.0)
        }
        "Text" => {
            let len = node.label.as_deref().map_or(0, str::len) as f32;
            (
                (len * fs * 0.56).max(40.0) + pad * 2.0,
                fs * 1.45 + pad * 2.0,
            )
        }
        "Button" => {
            let len = node.label.as_deref().map_or(0, str::len) as f32;
            ((len * 8.2 + 28.0).max(96.0) + pad * 2.0, 36.0 + pad * 2.0)
        }
        "Switch" | "Checkbox" => {
            let raw = node.label.as_deref().unwrap_or("");
            let lbl = raw.rsplit_once(':').map_or(raw, |(l, _)| l);
            (
                (lbl.len() as f32 * 8.0 + 58.0).max(140.0) + pad * 2.0,
                30.0 + pad * 2.0,
            )
        }
        "ProgressBar" => (260.0 + pad * 2.0, 12.0 + pad * 2.0),
        "Slider" => (260.0 + pad * 2.0, 24.0 + pad * 2.0),
        _ => (180.0 + pad * 2.0, 34.0 + pad * 2.0),
    }
}

pub(super) fn layout_and_paint(
    node: &ViewNode,
    x: f32,
    y: f32,
    avail_w: f32,
    pal: &RunnerPalette,
    dl: &mut DisplayList,
    hits: &mut Vec<HitTarget>,
) -> (f32, f32) {
    let pad = node.modifiers.padding.unwrap_or(0.0);
    let fs = node.modifiers.font_size.unwrap_or(14.0);
    let radius = node.modifiers.corner_radius.unwrap_or(8.0);
    let (mw, mh) = measure_node(node);
    let w = if node.modifiers.width_fill {
        avail_w
    } else {
        mw
    };

    match node.kind.as_str() {
        "VStack" => {
            let mut cy = y + pad;
            for child in &node.children {
                let (_, ch) =
                    layout_and_paint(child, x + pad, cy, (w - pad * 2.0).max(0.0), pal, dl, hits);
                cy += ch + node.spacing;
            }
        }
        "HStack" => {
            let mut cx = x + pad;
            for child in &node.children {
                let (cw, _) = layout_and_paint(
                    child,
                    cx,
                    y + pad,
                    (avail_w - pad * 2.0).max(0.0),
                    pal,
                    dl,
                    hits,
                );
                cx += cw + node.spacing;
            }
        }
        "Text" => {
            let label = node.label.as_deref().unwrap_or("");
            dl.push(DrawCommand::TextRun {
                origin: (x + pad, y + pad + 2.0),
                text: label.to_string(),
                font_size: fs,
                color: pal.fg,
            });
        }
        "Button" => {
            let rect = Rect::new(x, y, w, mh);
            let style = node
                .modifiers
                .button_style
                .unwrap_or(astra_widgets::ButtonStyle::Secondary);
            let (bg, border, fg) = match style {
                astra_widgets::ButtonStyle::Primary => {
                    (pal.accent, pal.accent, rgba(1.0, 1.0, 1.0, 1.0))
                }
                astra_widgets::ButtonStyle::Destructive => (
                    rgba(0.86, 0.24, 0.26, 1.0),
                    rgba(0.92, 0.34, 0.36, 1.0),
                    rgba(1.0, 1.0, 1.0, 1.0),
                ),
                astra_widgets::ButtonStyle::Ghost => {
                    (rgba(0.0, 0.0, 0.0, 0.0), rgba(0.0, 0.0, 0.0, 0.0), pal.fg)
                }
                astra_widgets::ButtonStyle::Secondary => (pal.surface, pal.border, pal.fg),
            };
            if bg.a > 0.0 {
                dl.push(DrawCommand::RoundedRect {
                    rect,
                    radius,
                    color: bg,
                });
            }
            if border.a > 0.0 {
                dl.push(DrawCommand::RoundedBorder {
                    rect,
                    radius,
                    width: 1.0,
                    color: border,
                });
            }
            dl.push(DrawCommand::TextRun {
                origin: (x + 14.0, y + 9.0),
                text: node.label.as_deref().unwrap_or("").to_string(),
                font_size: 13.5,
                color: fg,
            });
            if let Some(ref action_id) = node.modifiers.on_click {
                hits.push(HitTarget {
                    rect,
                    action_id: action_id.clone(),
                    is_slider: false,
                });
            }
        }
        "Switch" => {
            let raw = node.label.as_deref().unwrap_or("");
            let (lbl, on) = raw
                .rsplit_once(':')
                .map_or((raw, false), |(l, v)| (l, v == "true"));
            let track = Rect::new(x, y + 4.0, 42.0, 22.0);
            dl.push(DrawCommand::RoundedRect {
                rect: track,
                radius: 11.0,
                color: if on { pal.accent } else { pal.surface },
            });
            if !on {
                dl.push(DrawCommand::RoundedBorder {
                    rect: track,
                    radius: 11.0,
                    width: 1.0,
                    color: pal.border,
                });
            }
            let thumb_x = if on { track.x + 22.0 } else { track.x + 3.0 };
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(thumb_x, track.y + 3.0, 16.0, 16.0),
                radius: 8.0,
                color: rgba(1.0, 1.0, 1.0, 1.0),
            });
            dl.push(DrawCommand::TextRun {
                origin: (track.x + 52.0, y + 6.0),
                text: lbl.to_string(),
                font_size: 13.5,
                color: pal.fg,
            });
            if let Some(ref action_id) = node.modifiers.on_click {
                hits.push(HitTarget {
                    rect: Rect::new(x, y, w, mh),
                    action_id: action_id.clone(),
                    is_slider: false,
                });
            }
        }
        "Checkbox" => {
            let raw = node.label.as_deref().unwrap_or("");
            let (lbl, checked) = raw
                .rsplit_once(':')
                .map_or((raw, false), |(l, v)| (l, v == "true"));
            let bx = Rect::new(x, y + 6.0, 18.0, 18.0);
            dl.push(DrawCommand::RoundedRect {
                rect: bx,
                radius: 4.0,
                color: if checked { pal.accent } else { pal.surface },
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: bx,
                radius: 4.0,
                width: 1.0,
                color: if checked { pal.accent } else { pal.border },
            });
            if checked {
                dl.push(DrawCommand::TextRun {
                    origin: (bx.x + 4.0, bx.y + 1.0),
                    text: "✓".into(),
                    font_size: 12.5,
                    color: rgba(1.0, 1.0, 1.0, 1.0),
                });
            }
            dl.push(DrawCommand::TextRun {
                origin: (bx.x + 28.0, y + 6.0),
                text: lbl.to_string(),
                font_size: 13.5,
                color: pal.fg,
            });
            if let Some(ref action_id) = node.modifiers.on_click {
                hits.push(HitTarget {
                    rect: Rect::new(x, y, w, mh),
                    action_id: action_id.clone(),
                    is_slider: false,
                });
            }
        }
        "ProgressBar" => {
            let frac = node
                .label
                .as_deref()
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let track = Rect::new(x, y + 2.0, w, 8.0);
            dl.push(DrawCommand::RoundedRect {
                rect: track,
                radius: 4.0,
                color: pal.surface,
            });
            if frac > 0.0 {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(track.x, track.y, (track.width * frac).max(8.0), 8.0),
                    radius: 4.0,
                    color: pal.accent,
                });
            }
        }
        "Slider" => {
            let frac = node
                .label
                .as_deref()
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let track = Rect::new(x, y + 9.0, w, 6.0);
            dl.push(DrawCommand::RoundedRect {
                rect: track,
                radius: 3.0,
                color: pal.surface,
            });
            let fill_w = (track.width * frac).max(0.0);
            if fill_w > 0.0 {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(track.x, track.y, fill_w.max(6.0), 6.0),
                    radius: 3.0,
                    color: pal.accent,
                });
            }
            let knob_x = track.x + fill_w - 8.0;
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(
                    knob_x.clamp(track.x, track.x + track.width - 16.0),
                    y + 4.0,
                    16.0,
                    16.0,
                ),
                radius: 8.0,
                color: rgba(1.0, 1.0, 1.0, 1.0),
            });
            dl.push(DrawCommand::RoundedBorder {
                rect: Rect::new(
                    knob_x.clamp(track.x, track.x + track.width - 16.0),
                    y + 4.0,
                    16.0,
                    16.0,
                ),
                radius: 8.0,
                width: 1.5,
                color: pal.accent,
            });
            if let Some(ref action_id) = node.modifiers.on_click {
                hits.push(HitTarget {
                    rect: Rect::new(x, y, w, mh),
                    action_id: action_id.clone(),
                    is_slider: true,
                });
            }
        }
        _ => {
            let rect = Rect::new(x, y, w, mh);
            dl.push(DrawCommand::RoundedRect {
                rect,
                radius,
                color: pal.surface,
            });
            dl.push(DrawCommand::RoundedBorder {
                rect,
                radius,
                width: 1.0,
                color: pal.border,
            });
            dl.push(DrawCommand::TextRun {
                origin: (x + 12.0, y + 8.0),
                text: format!("{}: {}", node.kind, node.label.as_deref().unwrap_or("")),
                font_size: 13.0,
                color: pal.fg,
            });
            if let Some(ref action_id) = node.modifiers.on_click {
                hits.push(HitTarget {
                    rect,
                    action_id: action_id.clone(),
                    is_slider: false,
                });
            }
        }
    }
    (w, mh)
}
