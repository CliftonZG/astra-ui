//! Standalone SVG exporter for [`BoardScene`].

use super::rough::FillStyle;
use super::scene::{BoardScene, BoardShape};
use astra_style_layout::Color;

/// Exports an entire [`BoardScene`] as a self-contained SVG document string.
#[must_use]
pub fn export_board_svg(scene: &BoardScene) -> String {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for e in scene.elements_sorted() {
        if let Some(pts) = scene.resolve_connector_points(e) {
            for (x, y) in pts {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        } else {
            min_x = min_x.min(e.rect.x);
            min_y = min_y.min(e.rect.y);
            max_x = max_x.max(e.rect.x + e.rect.width);
            max_y = max_y.max(e.rect.y + e.rect.height);
        }
    }
    if !min_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 400.0;
        max_y = 300.0;
    }

    let pad = 24.0;
    let vx = min_x - pad;
    let vy = min_y - pad;
    let vw = (max_x - min_x + pad * 2.0).max(100.0);
    let vh = (max_y - min_y + pad * 2.0).max(100.0);

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{vx:.1} {vy:.1} {vw:.1} {vh:.1}\">\n"
    );

    for e in scene.elements_sorted() {
        let stroke = css_hex(e.stroke_color);
        let fill = if e.rough.fill_style == FillStyle::None || e.fill_color.a <= 0.01 {
            "none".to_string()
        } else {
            css_hex(e.fill_color)
        };
        match &e.shape {
            BoardShape::Rect { .. } | BoardShape::Frame { .. } => {
                let r = match e.shape {
                    BoardShape::Rect { radius } => radius,
                    _ => 8.0,
                };
                svg.push_str(&format!(
                    "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{r:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{:.1}\"/>\n",
                    e.rect.x, e.rect.y, e.rect.width, e.rect.height, e.stroke_width
                ));
            }
            BoardShape::StickyNote => {
                svg.push_str(&format!(
                    "  <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"4\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>\n",
                    e.rect.x, e.rect.y, e.rect.width, e.rect.height
                ));
            }
            BoardShape::Ellipse => {
                let (cx, cy) = e.center();
                svg.push_str(&format!(
                    "  <ellipse cx=\"{cx:.1}\" cy=\"{cy:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{:.1}\"/>\n",
                    e.rect.width * 0.5, e.rect.height * 0.5, e.stroke_width
                ));
            }
            BoardShape::Diamond => {
                let r = e.rect;
                svg.push_str(&format!(
                    "  <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{:.1}\"/>\n",
                    r.x + r.width * 0.5, r.y,
                    r.x + r.width, r.y + r.height * 0.5,
                    r.x + r.width * 0.5, r.y + r.height,
                    r.x, r.y + r.height * 0.5,
                    e.stroke_width
                ));
            }
            BoardShape::Connector { .. } => {
                if let Some(pts) = scene.resolve_connector_points(e) {
                    let d: String = pts
                        .iter()
                        .map(|(x, y)| format!("{x:.1},{y:.1}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    svg.push_str(&format!(
                        "  <polyline points=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{:.1}\"/>\n",
                        e.stroke_width
                    ));
                }
            }
            BoardShape::Freehand { samples, .. } => {
                let d: String = samples
                    .iter()
                    .map(|s| format!("{:.1},{:.1}", s.x, s.y))
                    .collect::<Vec<_>>()
                    .join(" ");
                svg.push_str(&format!(
                    "  <polyline points=\"{d}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{:.1}\"/>\n",
                    e.stroke_width
                ));
            }
            BoardShape::Text { .. } => {}
        }
        if !e.label.is_empty() {
            let (cx, cy) = e.center();
            svg.push_str(&format!(
                "  <text x=\"{cx:.1}\" y=\"{cy:.1}\" text-anchor=\"middle\" fill=\"{stroke}\" font-size=\"14\">{}</text>\n",
                e.label
            ));
        }
    }
    svg.push_str("</svg>\n");
    svg
}

fn css_hex(c: Color) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}
