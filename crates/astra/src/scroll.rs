//! First-class scrollable and virtualized list containers (`ScrollView`, `LazyColumn`, `LazyRow`).
//!
//! All three reuse [`ScrollState2D`] with built-in per-gesture axis locking so slow
//! diagonal trackpad gestures never snap back in the opposite direction, and paint
//! proportional overlay scrollbar thumbs only when content exceeds the viewport.

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::ThemeTokens;
use astra_widgets::{
    ScrollAxis, ScrollState2D, ScrollbarStyle, View, ViewId, ViewModifier, ViewNode, VirtualListModel,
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
        let mut parts = raw.split(',');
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

    /// Computes the visible index range `[start, end)` in O(1) time for virtualized lists.
    #[must_use]
    pub fn visible_range(&self, state: &ScrollState2D) -> (usize, usize, f32) {
        if self.total_items == 0 || self.item_extent <= 0.0 {
            return (0, 0, 0.0);
        }
        let model = VirtualListModel::new(self.total_items, self.item_extent.round() as u32, self.overscan);
        let (scroll_px, vp_px) = match self.axis {
            ScrollAxis::Horizontal => (state.offset_x.max(0.0) as u32, self.viewport_w.max(1.0) as u32),
            ScrollAxis::Vertical => (state.offset_y.max(0.0) as u32, self.viewport_h.max(1.0) as u32),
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

struct ScrollbarPaintCtx<'a> {
    style: &'a ScrollbarStyle,
    hovered: bool,
    active: bool,
}

/// Paints a subtle clipped viewport frame and proportional overlay scrollbar thumb
/// using the customizable [`ScrollbarStyle`] tokens.
pub fn paint_scroll_chrome(
    rect: Rect,
    spec: ScrollSpec,
    state: &ScrollState2D,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let style = ScrollbarStyle::default();
    paint_scroll_chrome_styled(
        rect,
        spec,
        state,
        theme,
        ScrollbarPaintCtx { style: &style, hovered: false, active: false },
        dl,
    );
}

/// Paints a clipped overlay scrollbar configured via [`ScrollbarStyle`].
fn paint_scroll_chrome_styled(
    rect: Rect,
    spec: ScrollSpec,
    state: &ScrollState2D,
    theme: &ThemeTokens,
    ctx: ScrollbarPaintCtx<'_>,
    dl: &mut DisplayList,
) {
    let ScrollbarPaintCtx { style, hovered, active } = ctx;
    let fg = theme.foreground;
    let track_bg = ColorRgba { r: fg.r, g: fg.g, b: fg.b, a: 0.06 };
    let [r, g, b, a] = style.color_for(hovered, active);
    let thumb_fg = ColorRgba { r, g, b, a };
    match spec.axis {
        ScrollAxis::Vertical => {
            let vp = (rect.x, rect.y, rect.width, rect.height);
            if let Some((rx, ry, rw, rh)) = style.vertical_thumb_rect(vp, state, spec.content_extent) {
                let (tx, ty, tw, tl) = style.vertical_track(vp);
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(tx, ty, tw, tl),
                    radius: style.corner_radius,
                    color: track_bg,
                });
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(rx, ry, rw, rh),
                    radius: style.corner_radius,
                    color: thumb_fg,
                });
            }
        }
        ScrollAxis::Horizontal => {
            let track_len = (rect.width - style.inset_top - style.inset_bottom).max(0.0);
            let m = state.thumb_metrics_x(rect.width, spec.content_extent, track_len, style.min_thumb_len);
            if m.visible {
                let w = style.width.max(1.0);
                let y = rect.y + rect.height - style.inset_right - w;
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(rect.x + style.inset_top, y, track_len, w),
                    radius: style.corner_radius,
                    color: track_bg,
                });
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(rect.x + style.inset_top + m.offset, y, m.length, w),
                    radius: style.corner_radius,
                    color: thumb_fg,
                });
            }
        }
    }
}

/// Declarative scrollable container wrapping static child content along one primary axis.
pub struct ScrollView {
    pub axis: ScrollAxis,
    pub viewport: (f32, f32),
    pub content_extent: f32,
    pub spacing: f32,
    pub modifiers: ViewModifier,
    children: Vec<ViewNode>,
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
    pub fn push(mut self, child: impl View) -> Self {
        let mut next = 10_000 + self.children.len() as u64;
        self.children.push(child.into_node(&mut next));
        self
    }
}

impl View for ScrollView {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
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
        ViewNode {
            id,
            kind: "ScrollView".into(),
            label: Some(spec.encode()),
            spacing: self.spacing,
            modifiers: self.modifiers,
            children: self.children,
        }
    }
}

/// O(1) virtualized vertical list descriptor backed by [`VirtualListModel`] and [`ScrollState2D`].
pub struct LazyColumn {
    pub viewport: (f32, f32),
    pub total_items: usize,
    pub item_height: f32,
    pub overscan: usize,
}

impl LazyColumn {
    #[must_use]
    pub fn new(viewport_w: f32, viewport_h: f32, total_items: usize, item_height: f32) -> Self {
        Self {
            viewport: (viewport_w, viewport_h),
            total_items,
            item_height: item_height.max(1.0),
            overscan: 2,
        }
    }

    #[must_use]
    pub fn overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }
}

impl View for LazyColumn {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let spec = ScrollSpec {
            axis: ScrollAxis::Vertical,
            viewport_w: self.viewport.0,
            viewport_h: self.viewport.1,
            content_extent: self.total_items as f32 * self.item_height,
            item_extent: self.item_height,
            total_items: self.total_items,
            overscan: self.overscan,
        };
        ViewNode {
            id,
            kind: "LazyColumn".into(),
            label: Some(spec.encode()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

/// O(1) virtualized horizontal strip descriptor backed by [`VirtualListModel`] and [`ScrollState2D`].
pub struct LazyRow {
    pub viewport: (f32, f32),
    pub total_items: usize,
    pub item_width: f32,
    pub overscan: usize,
}

impl LazyRow {
    #[must_use]
    pub fn new(viewport_w: f32, viewport_h: f32, total_items: usize, item_width: f32) -> Self {
        Self {
            viewport: (viewport_w, viewport_h),
            total_items,
            item_width: item_width.max(1.0),
            overscan: 2,
        }
    }

    #[must_use]
    pub fn overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }
}

impl View for LazyRow {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let spec = ScrollSpec {
            axis: ScrollAxis::Horizontal,
            viewport_w: self.viewport.0,
            viewport_h: self.viewport.1,
            content_extent: self.total_items as f32 * self.item_width,
            item_extent: self.item_width,
            total_items: self.total_items,
            overscan: self.overscan,
        };
        ViewNode {
            id,
            kind: "LazyRow".into(),
            label: Some(spec.encode()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

/// Creates a vertical [`ScrollView`].
#[must_use]
pub fn scroll_view(viewport_w: f32, viewport_h: f32, content_h: f32) -> ScrollView {
    ScrollView::vertical(viewport_w, viewport_h, content_h)
}

/// Creates a virtualized [`LazyColumn`].
#[must_use]
pub fn lazy_column(viewport_w: f32, viewport_h: f32, total_items: usize, item_height: f32) -> LazyColumn {
    LazyColumn::new(viewport_w, viewport_h, total_items, item_height)
}

/// Creates a virtualized [`LazyRow`].
#[must_use]
pub fn lazy_row(viewport_w: f32, viewport_h: f32, total_items: usize, item_width: f32) -> LazyRow {
    LazyRow::new(viewport_w, viewport_h, total_items, item_width)
}
