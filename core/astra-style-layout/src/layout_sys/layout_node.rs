//! Layout node descriptor, sizing constraints, and Flexbox alignment/wrap enums.

use crate::bidi_layout::LogicalEdges;
use crate::tokens::{Edges, Length};
use serde::{Deserialize, Serialize};

/// Statistics emitted by [`crate::LayoutTree::compute_layout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutStats {
    pub recomputed: usize,
    pub cached: usize,
}

/// Layout container display mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DisplayMode {
    #[default]
    Flex,
    Grid,
    Stack,
    Block,
    None,
}

/// Primary axis for flex layout containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FlexDirection {
    Row,
    #[default]
    Column,
}

/// Available bounding constraints passed top-down during layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Constraints {
    pub max_width: f32,
    pub max_height: f32,
}

/// Computed rectangle in parent/window logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Whether flex children stay on one line or wrap onto multiple lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
}

/// Main-axis distribution of free space inside a flex container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JustifyContent {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

/// Cross-axis alignment of children inside a flex line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AlignItems {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

/// Node definition in the incremental [`crate::LayoutTree`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutNode {
    pub id: u64,
    pub parent: Option<u64>,
    pub children: Vec<u64>,
    pub display: DisplayMode,
    pub direction: FlexDirection,
    #[serde(default)]
    pub flex_grow: f32,
    #[serde(default)]
    pub flex_shrink: f32,
    #[serde(default)]
    pub flex_basis: Option<f32>,
    #[serde(default)]
    pub flex_wrap: FlexWrap,
    #[serde(default)]
    pub justify_content: JustifyContent,
    #[serde(default)]
    pub align_items: AlignItems,
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub min_height: Option<f32>,
    #[serde(default)]
    pub max_height: Option<f32>,
    pub gap: f32,
    pub grid_columns: usize,
    pub padding: Edges,
    /// Optional start/end logical padding overriding physical `padding` for resolved direction.
    #[serde(default)]
    pub logical_padding: Option<LogicalEdges>,
    /// Optional subtree direction override (`Some(false)` = LTR, `Some(true)` = RTL).
    #[serde(default)]
    pub dir_override: Option<bool>,
    #[serde(default)]
    pub margin: Edges,
    #[serde(default)]
    pub aspect_ratio: Option<f32>,
    pub width: Length,
    pub height: Length,
    pub intrinsic_size: (f32, f32),
    /// Limit an auto-sized wrapping leaf to the width allocated by its parent.
    #[serde(default)]
    pub constrain_auto_width: bool,
    #[serde(default)]
    pub is_relayout_boundary: bool,
    pub dirty: bool,
    pub cached_constraints: Option<Constraints>,
    #[serde(skip)]
    pub cached_rtl: bool,
    pub rect: LayoutRect,
}

impl LayoutNode {
    /// Creates a leaf node with intrinsic `(width, height)`.
    #[must_use]
    pub fn leaf(id: u64, width: f32, height: f32) -> Self {
        Self {
            id,
            parent: None,
            children: Vec::new(),
            display: DisplayMode::Block,
            direction: FlexDirection::Column,
            flex_grow: 0.0,
            flex_shrink: 0.0,
            flex_basis: None,
            flex_wrap: FlexWrap::NoWrap,
            justify_content: JustifyContent::Start,
            align_items: AlignItems::Start,
            min_width: None,
            max_width: None,
            min_height: None,
            max_height: None,
            gap: 0.0,
            grid_columns: 1,
            padding: Edges::default(),
            logical_padding: None,
            dir_override: None,
            margin: Edges::default(),
            aspect_ratio: None,
            width: Length::Auto,
            height: Length::Auto,
            intrinsic_size: (width, height),
            constrain_auto_width: false,
            is_relayout_boundary: false,
            dirty: true,
            cached_constraints: None,
            cached_rtl: false,
            rect: LayoutRect::default(),
        }
    }

    /// Creates a flex container node.
    #[must_use]
    pub fn flex(id: u64, direction: FlexDirection, gap: f32) -> Self {
        Self {
            display: DisplayMode::Flex,
            direction,
            gap,
            ..Self::leaf(id, 0.0, 0.0)
        }
    }

    /// Creates an overlay stack container where all children overlap inside the same box.
    #[must_use]
    pub fn stack(id: u64) -> Self {
        Self {
            display: DisplayMode::Stack,
            ..Self::leaf(id, 0.0, 0.0)
        }
    }

    /// Creates a grid container node with at least 1 column.
    #[must_use]
    pub fn grid(id: u64, columns: usize, gap: f32) -> Self {
        Self {
            display: DisplayMode::Grid,
            direction: FlexDirection::Row,
            gap,
            grid_columns: columns.max(1),
            ..Self::leaf(id, 0.0, 0.0)
        }
    }

    /// Creates a flexible empty spacer leaf (`flex_grow: 1.0`).
    #[must_use]
    pub fn spacer(id: u64) -> Self {
        Self::leaf(id, 0.0, 0.0).with_flex_grow(1.0)
    }

    /// Sets the `flex_grow` factor used to distribute free main-axis space.
    #[must_use]
    pub fn with_flex_grow(mut self, grow: f32) -> Self {
        self.flex_grow = grow.max(0.0);
        self
    }

    /// Sets the `flex_shrink` factor used when children overflow a `NoWrap` flex container.
    #[must_use]
    pub fn with_flex_shrink(mut self, shrink: f32) -> Self {
        self.flex_shrink = shrink.max(0.0);
        self
    }

    /// Sets an explicit main-axis base size in logical pixels before flex grow/shrink.
    #[must_use]
    pub fn with_flex_basis(mut self, basis: f32) -> Self {
        self.flex_basis = Some(basis.max(0.0));
        self
    }

    /// Sets outer margin insets reserved around this node in flex placement and sizing.
    #[must_use]
    pub fn with_margin(mut self, margin: Edges) -> Self {
        self.margin = margin;
        self
    }

    /// Sets the preferred `width / height` aspect ratio when one axis is unspecified or zero.
    #[must_use]
    pub fn with_aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = (ratio.is_finite() && ratio > 0.0).then_some(ratio);
        self
    }

    /// Sets whether children wrap onto multiple lines when exceeding the main axis.
    #[must_use]
    pub fn with_flex_wrap(mut self, wrap: FlexWrap) -> Self {
        self.flex_wrap = wrap;
        self
    }

    /// Sets main-axis distribution of free space inside this flex container.
    #[must_use]
    pub fn with_justify(mut self, justify: JustifyContent) -> Self {
        self.justify_content = justify;
        self
    }

    /// Sets cross-axis alignment of children inside each flex line.
    #[must_use]
    pub fn with_align_items(mut self, align: AlignItems) -> Self {
        self.align_items = align;
        self
    }

    /// Sets minimum resolved `(width, height)` constraints.
    #[must_use]
    pub fn with_min_size(mut self, min_w: f32, min_h: f32) -> Self {
        self.min_width = Some(min_w.max(0.0));
        self.min_height = Some(min_h.max(0.0));
        self
    }

    /// Sets maximum resolved `(width, height)` constraints.
    #[must_use]
    pub fn with_max_size(mut self, max_w: f32, max_h: f32) -> Self {
        self.max_width = Some(max_w.max(0.0));
        self.max_height = Some(max_h.max(0.0));
        self
    }

    /// Explicitly marks this node as a relayout boundary that stops upward dirty bubbling.
    #[must_use]
    pub fn with_relayout_boundary(mut self, enabled: bool) -> Self {
        self.is_relayout_boundary = enabled;
        self
    }

    /// Resolves effective padding for the given writing direction.
    #[must_use]
    pub const fn resolved_padding(&self, is_rtl: bool) -> Edges {
        match self.logical_padding {
            Some(logical) => logical.resolve(is_rtl),
            None => self.padding,
        }
    }

    /// Sets direction-aware `(start, top, end, bottom)` padding resolved during layout.
    #[must_use]
    pub fn with_logical_padding(mut self, edges: LogicalEdges) -> Self {
        self.logical_padding = Some(edges);
        self
    }

    /// Forces this subtree to lay out as LTR (`Some(false)`) or RTL (`Some(true)`).
    #[must_use]
    pub fn with_dir_override(mut self, is_rtl: Option<bool>) -> Self {
        self.dir_override = is_rtl;
        self
    }

    /// Returns `true` when this node's size is fixed or explicitly isolated from ancestors.
    #[must_use]
    pub fn is_boundary(&self) -> bool {
        self.is_relayout_boundary
            || (matches!(self.width, Length::Px(_) | Length::Fill)
                && matches!(self.height, Length::Px(_) | Length::Fill))
    }
}
