//! First-class scrollable and virtualized list containers (`ScrollView`, `LazyColumn`, `LazyRow`).
//!
//! All three reuse [`ScrollState2D`] with built-in per-gesture axis locking so slow
//! diagonal trackpad gestures never snap back in the opposite direction, and paint
//! interactive proportional overlay scrollbar thumbs only when content exceeds the viewport.

pub(crate) mod input;

pub(crate) use input::ScrollbarDrag;

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::ThemeTokens;
use astra_widgets::{
    ScrollAxis, ScrollState2D, ScrollbarStyle, View, ViewId, ViewModifier, ViewNode,
    VirtualListModel,
};

/// Encoded layout metadata carried on `ScrollView` / `LazyColumn` / `LazyRow` [`ViewNode`]s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollSpec {
    pub axis: ScrollAxis,
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub content_extent: f32,
    pub item_extent: f32,
    pub total_items: usize,
    pub overscan: usize,
}

impl ScrollSpec {
    /// Parses a serialized `ScrollSpec` from a node's `label` field.
    #[must_use]
    pub fn decode(raw: &str) -> Option<Self> {
        let head = raw.split('|').next()?;
        let mut parts = head.split(',');
        let axis = match parts.next()? {
            "H" => ScrollAxis::Horizontal,
            "V" => ScrollAxis::Vertical,
            _ => return None,
        };
        Some(Self {
            axis,
            viewport_w: parts.next()?.parse().ok()?,
            viewport_h: parts.next()?.parse().ok()?,
            content_extent: parts.next()?.parse().ok()?,
            item_extent: parts.next()?.parse().ok()?,
            total_items: parts.next()?.parse().ok()?,
            overscan: parts.next()?.parse().ok()?,
        })
    }

    /// Serializes this spec into a compact string for [`ViewNode::label`].
    #[must_use]
    pub fn encode(&self) -> String {
        let ax = match self.axis {
            ScrollAxis::Horizontal => "H",
            ScrollAxis::Vertical => "V",
        };
        format!(
            "{ax},{:.1},{:.1},{:.1},{:.1},{},{}",
            self.viewport_w,
            self.viewport_h,
            self.content_extent,
            self.item_extent,
            self.total_items,
            self.overscan
        )
    }

    /// Returns `(content_width, content_height)` for clamping [`ScrollState2D`].
    #[must_use]
    pub fn content_size(&self) -> (f32, f32) {
        match self.axis {
            ScrollAxis::Horizontal => (self.content_extent, self.viewport_h),
            ScrollAxis::Vertical => (self.viewport_w, self.content_extent),
        }
    }

    /// Returns `(viewport_width, viewport_height)`.
    #[must_use]
    pub fn viewport_size(&self) -> (f32, f32) {
        (self.viewport_w, self.viewport_h)
    }

    /// Returns the primary-axis viewport length (`viewport_w` or `viewport_h`).
    #[must_use]
    pub fn viewport_extent(&self) -> f32 {
        match self.axis {
            ScrollAxis::Horizontal => self.viewport_w,
            ScrollAxis::Vertical => self.viewport_h,
        }
    }

    /// Returns the maximum valid scroll offset along the primary axis.
    #[must_use]
    pub fn max_scroll(&self) -> f32 {
        (self.content_extent - self.viewport_extent()).max(0.0)
    }

    /// Computes the visible index range `[start, end)` in O(1) time for virtualized lists.
    #[must_use]
    pub fn visible_range(&self, state: &ScrollState2D) -> (usize, usize, f32) {
        if self.total_items == 0 || self.item_extent <= 0.0 {
            return (0, 0, 0.0);
        }
        let model = VirtualListModel::new(
            self.total_items,
            self.item_extent.round() as u32,
            self.overscan,
        );
        let (scroll_px, vp_px) = match self.axis {
            ScrollAxis::Horizontal => (
                state.offset_x.max(0.0) as u32,
                self.viewport_w.max(1.0) as u32,
            ),
            ScrollAxis::Vertical => (
                state.offset_y.max(0.0) as u32,
                self.viewport_h.max(1.0) as u32,
            ),
        };
        let r = model.visible_range(scroll_px, vp_px);
        (r.start, r.end, r.offset_y as f32)
    }
}

/// Returns `true` if `node.kind` is a scrollable container (`ScrollView`, `LazyColumn`, `LazyRow`).
#[must_use]
pub fn is_scroll_kind(kind: &str) -> bool {
    matches!(kind, "ScrollView" | "LazyColumn" | "LazyRow")
}

/// Live interaction, style, and fade clock state passed when painting an overlay scrollbar.
#[derive(Debug, Clone, Copy)]
pub struct ScrollbarPaintState<'a> {
    pub style: &'a ScrollbarStyle,
    pub hovered: bool,
    pub active: bool,
    pub is_rtl: bool,
    pub now_secs: f64,
}

/// Paints a subtle clipped viewport frame and proportional overlay scrollbar thumb
/// using the default [`ScrollbarStyle`] tokens.
pub fn paint_scroll_chrome(
    rect: Rect,
    spec: ScrollSpec,
    state: &ScrollState2D,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    paint_scroll_chrome_for_dir(rect, spec, state, theme, false, dl);
}

/// Paints scroll chrome honoring `is_rtl` (vertical scrollbars anchor to the left edge in RTL).
pub fn paint_scroll_chrome_for_dir(
    rect: Rect,
    spec: ScrollSpec,
    state: &ScrollState2D,
    theme: &ThemeTokens,
    is_rtl: bool,
    dl: &mut DisplayList,
) {
    let style = ScrollbarStyle::default();
    paint_scroll_chrome_interactive(
        rect,
        spec,
        state,
        theme,
        ScrollbarPaintState {
            style: &style,
            hovered: false,
            active: false,
            is_rtl,
            now_secs: 0.0,
        },
        dl,
    );
}

/// Paints a clipped overlay scrollbar configured via [`ScrollbarPaintState`], honoring hover/active
/// width expansion, interactive colors, RTL edge alignment, and `WhenScrolling` fade opacity.
pub fn paint_scroll_chrome_interactive(
    rect: Rect,
    spec: ScrollSpec,
    state: &ScrollState2D,
    theme: &ThemeTokens,
    paint: ScrollbarPaintState<'_>,
    dl: &mut DisplayList,
) {
    let ScrollbarPaintState {
        style,
        hovered,
        active,
        is_rtl,
        now_secs,
    } = paint;
    let factor = style.opacity_factor(state.last_activity_secs(), now_secs, hovered, active);
    let Some([r, g, b, a]) =
        style.color_for_at(state.last_activity_secs(), now_secs, hovered, active)
    else {
        return;
    };
    let fg = theme.foreground;
    let track_alpha = if active {
        0.14
    } else if hovered {
        0.10
    } else {
        0.06
    };
    let track_bg = ColorRgba {
        r: fg.r,
        g: fg.g,
        b: fg.b,
        a: track_alpha * factor,
    };
    let thumb_fg = ColorRgba { r, g, b, a };
    let radius = style.radius_for(hovered, active);
    let vp = (rect.x, rect.y, rect.width, rect.height);
    match spec.axis {
        ScrollAxis::Vertical => {
            if let Some((rx, ry, rw, rh)) = style.vertical_thumb_rect_aligned(
                vp,
                state,
                spec.content_extent,
                hovered,
                active,
                is_rtl,
            ) {
                let (tx, ty, tw, tl) = style.vertical_track_aligned(vp, hovered, active, is_rtl);
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(tx, ty, tw, tl),
                    radius,
                    color: track_bg,
                });
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(rx, ry, rw, rh),
                    radius,
                    color: thumb_fg,
                });
            }
        }
        ScrollAxis::Horizontal => {
            if let Some((rx, ry, rw, rh)) =
                style.horizontal_thumb_rect_for(vp, state, spec.content_extent, hovered, active)
            {
                let (tx, ty, tl, th) = style.horizontal_track_for(vp, hovered, active);
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(tx, ty, tl, th),
                    radius,
                    color: track_bg,
                });
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(rx, ry, rw, rh),
                    radius,
                    color: thumb_fg,
                });
            }
        }
    }
}

type ScrollChildBuilder = Box<dyn FnOnce(&mut u64) -> ViewNode>;

/// Declarative scrollable container wrapping static child content along one primary axis.
pub struct ScrollView {
    pub axis: ScrollAxis,
    pub viewport: (f32, f32),
    pub content_extent: f32,
    pub spacing: f32,
    pub modifiers: ViewModifier,
    children: Vec<ScrollChildBuilder>,
}

impl ScrollView {
    #[must_use]
    pub fn vertical(viewport_w: f32, viewport_h: f32, content_h: f32) -> Self {
        Self::new(ScrollAxis::Vertical, (viewport_w, viewport_h), content_h)
    }

    #[must_use]
    pub fn horizontal(viewport_w: f32, viewport_h: f32, content_w: f32) -> Self {
        Self::new(ScrollAxis::Horizontal, (viewport_w, viewport_h), content_w)
    }

    #[must_use]
    pub fn new(axis: ScrollAxis, viewport: (f32, f32), content_extent: f32) -> Self {
        Self {
            axis,
            viewport,
            content_extent,
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn push(mut self, child: impl View + 'static) -> Self {
        self.children
            .push(Box::new(move |next| child.into_node(next)));
        self
    }

    /// Stable identity preserving the scroll position when sibling views change.
    #[must_use]
    pub fn scroll_id(mut self, id: impl Into<String>) -> Self {
        self.modifiers.scroll_id = Some(id.into());
        self
    }
}

impl View for ScrollView {
    fn into_node(mut self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let spec = ScrollSpec {
            axis: self.axis,
            viewport_w: self.viewport.0,
            viewport_h: self.viewport.1,
            content_extent: self.content_extent,
            item_extent: 0.0,
            total_items: 0,
            overscan: 0,
        };
        self.modifiers.width = Some(self.viewport.0);
        self.modifiers.height = Some(self.viewport.1);
        self.modifiers.clip = true;
        ViewNode {
            id,
            kind: "ScrollView".into(),
            label: Some(spec.encode().into()),
            spacing: self.spacing,
            modifiers: self.modifiers,
            children: self
                .children
                .into_iter()
                .map(|build| build(next_id))
                .collect(),
        }
    }
}

pub use crate::lazy::{lazy_column, lazy_row, LazyColumn, LazyMeta, LazyRow};

/// Creates a vertical [`ScrollView`].
#[must_use]
pub fn scroll_view(viewport_w: f32, viewport_h: f32, content_h: f32) -> ScrollView {
    ScrollView::vertical(viewport_w, viewport_h, content_h)
}
