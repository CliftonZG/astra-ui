//! Opt-in layout debug overlay (`ASTRA_LAYOUT_DEBUG=1` or [`crate::AstraApp::set_layout_debug`]).
//!
//! Draws crisp bounding-box outlines for laid-out nodes and highlights children that overflow
//! their parent's bounds in red so clipped/overlapping layouts jump out immediately.

use crate::runtime::id_map::IdMap;
use crate::runtime::rect_map::RectMap;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_widgets::ViewNode;
use std::sync::OnceLock;

const OUTLINE_COLOR: ColorRgba = ColorRgba {
    r: 0.18,
    g: 0.72,
    b: 0.98,
    a: 0.45,
};

const OVERFLOW_COLOR: ColorRgba = ColorRgba {
    r: 0.98,
    g: 0.28,
    b: 0.32,
    a: 0.90,
};

/// Cached check for the `ASTRA_LAYOUT_DEBUG` environment variable (`"1"` or `"true"`).
pub(crate) fn env_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("ASTRA_LAYOUT_DEBUG")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    })
}

/// Appends debug bounding-box strokes onto `dl`, coloring overflowing children red.
pub(crate) fn paint_layout_debug(
    nodes: &IdMap<ViewNode>,
    rects: &RectMap,
    viewport: Rect,
    dl: &mut DisplayList,
) {
    for (id, rect) in rects.iter() {
        if rect.is_empty() || rect.intersect(viewport).is_none() {
            continue;
        }
        dl.push(DrawCommand::StrokeRect {
            rect,
            width: 1.0,
            color: OUTLINE_COLOR,
        });
        if let Some(node) = nodes.get(&id) {
            if matches!(node.kind.as_str(), "ScrollView" | "LazyColumn" | "LazyRow") {
                continue;
            }
            let right = rect.x + rect.width + 0.5;
            let bottom = rect.y + rect.height + 0.5;
            for child in &node.children {
                if let Some(cr) = rects.get_val(child.id.0) {
                    if cr.is_empty() {
                        continue;
                    }
                    let overflows = cr.x + cr.width > right
                        || cr.y + cr.height > bottom
                        || cr.x < rect.x - 0.5
                        || cr.y < rect.y - 0.5;
                    if overflows {
                        dl.push(DrawCommand::StrokeRect {
                            rect: cr,
                            width: 1.5,
                            color: OVERFLOW_COLOR,
                        });
                    }
                }
            }
        }
    }
}
