//! Resizable two-pane splitter: serializable [`SplitPane`] model plus the [`SplitPaneView`]
//! builder that wraps two child panes and an overlaid drag handle.
//!
//! Panes are supplied at construction through [`hsplit`], [`vsplit`], or [`split_pane`];
//! configuration (ratio, divider style, minimum extents, keyboard step, resize action) is
//! chained afterwards. The emitted node is a three-child stack:
//! `[leading pane, trailing pane, "SplitDivider"]`. The `astra` crate positions the panes and
//! divider from the [`SplitSpec`] encoded on the node's `label`.

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

type ViewBuilder = Box<dyn FnOnce(&mut u64) -> ViewNode>;

/// Split axis for a [`SplitPane`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SplitOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Divider appearance and hit sizing.
///
/// `thickness` is the drawn hairline/line width; `handle` is the (larger) pointer hit-target
/// width. The handle is an overlay and consumes zero layout space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DividerStyle {
    /// Drawn hairline/line width in logical px.
    pub thickness: f32,
    /// Pointer hit-target width in logical px (clamped to at least `thickness`).
    pub handle: f32,
}

impl Default for DividerStyle {
    fn default() -> Self {
        Self {
            thickness: 1.0,
            handle: 8.0,
        }
    }
}

/// Resizable two-pane splitter model with ratio clamping and collapse toggle.
///
/// This stays a plain serializable value; the interactive builder is [`SplitPaneView`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitPane {
    pub orientation: SplitOrientation,
    pub ratio: f32,
    pub min_ratio: f32,
    pub max_ratio: f32,
    pub collapsed: bool,
    pub modifiers: ViewModifier,
}

impl SplitPane {
    #[must_use]
    pub fn new(orientation: SplitOrientation, ratio: f32) -> Self {
        Self {
            orientation,
            ratio: ratio.clamp(0.1, 0.9),
            min_ratio: 0.1,
            max_ratio: 0.9,
            collapsed: false,
            modifiers: ViewModifier::default(),
        }
    }

    #[must_use]
    pub fn bounds(mut self, min_ratio: f32, max_ratio: f32) -> Self {
        let lo = min_ratio.clamp(0.0, 1.0);
        let hi = max_ratio.clamp(lo, 1.0);
        self.min_ratio = lo;
        self.max_ratio = hi;
        self.ratio = self.ratio.clamp(lo, hi);
        self
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.clamp(self.min_ratio, self.max_ratio);
    }

    pub fn drag_by(&mut self, delta_px: f32, total_px: f32) {
        if total_px > f32::EPSILON {
            self.set_ratio(self.ratio + delta_px / total_px);
        }
    }

    pub fn reset(&mut self) {
        self.collapsed = false;
        self.set_ratio(0.5);
    }
}

/// Compact, byte-stable geometry inputs carried on a `"SplitPane"` node's `label`.
///
/// All floats use fixed precision so identical frames serialize to identical strings, preserving
/// the zero-work repeat-frame invariant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitSpec {
    pub orientation: SplitOrientation,
    pub ratio: f32,
    pub min_ratio: f32,
    pub max_ratio: f32,
    pub collapsed: bool,
    pub thickness: f32,
    pub handle: f32,
    pub leading_min: f32,
    pub trailing_min: f32,
    pub keyboard_step: f32,
}

impl SplitSpec {
    /// Serializes this spec into a compact, byte-stable string for [`ViewNode::label`].
    #[must_use]
    pub fn encode(&self) -> String {
        let ax = match self.orientation {
            SplitOrientation::Horizontal => "H",
            SplitOrientation::Vertical => "V",
        };
        format!(
            "{ax},{:.4},{:.4},{:.4},{},{:.1},{:.1},{:.1},{:.1},{:.4}",
            self.ratio,
            self.min_ratio,
            self.max_ratio,
            u8::from(self.collapsed),
            self.thickness,
            self.handle,
            self.leading_min,
            self.trailing_min,
            self.keyboard_step,
        )
    }

    /// Parses a serialized [`SplitSpec`] from a node's `label` field.
    #[must_use]
    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split(',');
        let orientation = match parts.next()? {
            "H" => SplitOrientation::Horizontal,
            "V" => SplitOrientation::Vertical,
            _ => return None,
        };
        Some(Self {
            orientation,
            ratio: parts.next()?.parse().ok()?,
            min_ratio: parts.next()?.parse().ok()?,
            max_ratio: parts.next()?.parse().ok()?,
            collapsed: parts.next()? == "1",
            thickness: parts.next()?.parse().ok()?,
            handle: parts.next()?.parse().ok()?,
            leading_min: parts.next()?.parse().ok()?,
            trailing_min: parts.next()?.parse().ok()?,
            keyboard_step: parts.next()?.parse().ok()?,
        })
    }

    /// Clamps `ratio` into the configured `[min_ratio, max_ratio]` band.
    #[must_use]
    pub fn clamp_ratio(&self, ratio: f32) -> f32 {
        ratio.clamp(self.min_ratio, self.max_ratio)
    }
}

/// Interactive two-pane splitter builder wrapping the serializable [`SplitPane`] model.
pub struct SplitPaneView {
    model: SplitPane,
    divider: DividerStyle,
    leading_min: f32,
    trailing_min: f32,
    keyboard_step: f32,
    on_resize_id: Option<String>,
    leading: ViewBuilder,
    trailing: ViewBuilder,
}

impl SplitPaneView {
    fn new<L, T>(orientation: SplitOrientation, leading: L, trailing: T) -> Self
    where
        L: View + 'static,
        T: View + 'static,
    {
        Self {
            model: SplitPane::new(orientation, 0.5),
            divider: DividerStyle::default(),
            leading_min: 0.0,
            trailing_min: 0.0,
            keyboard_step: 0.02,
            on_resize_id: None,
            leading: Box::new(move |id| leading.into_node(id)),
            trailing: Box::new(move |id| trailing.into_node(id)),
        }
    }

    /// Initial split ratio of the leading/top pane. Defaults to `0.5`. Clamped to the configured
    /// min/max (and min-extent constraints) at layout time.
    #[must_use]
    pub fn ratio(mut self, ratio: f32) -> Self {
        self.model.set_ratio(ratio);
        self
    }

    /// Minimum logical extents (px) along the split axis for each pane. The ratio is clamped so
    /// neither pane falls below its minimum at layout time. Defaults to `0.0` / `0.0`.
    #[must_use]
    pub fn min_extents(mut self, leading_px: f32, trailing_px: f32) -> Self {
        self.leading_min = leading_px.max(0.0);
        self.trailing_min = trailing_px.max(0.0);
        self
    }

    /// Divider appearance and hit sizing. Defaults to thickness `1.0`, handle `8.0`.
    #[must_use]
    pub fn divider(mut self, style: DividerStyle) -> Self {
        self.divider = DividerStyle {
            thickness: style.thickness.max(0.0),
            handle: style.handle.max(style.thickness.max(0.0)),
        };
        self
    }

    /// Keyboard step as a fraction of the split extent (default `0.02` = 2% per arrow press).
    #[must_use]
    pub fn keyboard_step(mut self, fraction: f32) -> Self {
        self.keyboard_step = fraction.max(0.0);
        self
    }

    /// Action id routed when the divider ratio changes (fires live on every drag-move frame
    /// whose clamped ratio actually changed).
    #[must_use]
    pub fn on_resize_id(mut self, id: impl Into<String>) -> Self {
        self.on_resize_id = Some(id.into());
        self
    }

    fn spec(&self) -> SplitSpec {
        SplitSpec {
            orientation: self.model.orientation,
            ratio: self.model.ratio,
            min_ratio: self.model.min_ratio,
            max_ratio: self.model.max_ratio,
            collapsed: self.model.collapsed,
            thickness: self.divider.thickness,
            handle: self.divider.handle,
            leading_min: self.leading_min,
            trailing_min: self.trailing_min,
            keyboard_step: self.keyboard_step,
        }
    }
}

impl View for SplitPaneView {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let spec = self.spec();
        let on_resize = self.on_resize_id;
        let leading = (self.leading)(next_id);
        let trailing = (self.trailing)(next_id);
        let divider_id = ViewId(*next_id);
        *next_id += 1;
        let axis = match spec.orientation {
            SplitOrientation::Horizontal => "H",
            SplitOrientation::Vertical => "V",
        };
        let divider_label = format!("{axis}:{:.1}:{:.4}", spec.thickness, spec.ratio);
        let mut divider_mods = ViewModifier::default();
        if let Some(action) = &on_resize {
            divider_mods.on_click = Some(action.clone());
        }
        let divider = ViewNode {
            id: divider_id,
            kind: "SplitDivider".into(),
            label: Some(divider_label.into()),
            spacing: 0.0,
            modifiers: divider_mods,
            children: Vec::new(),
        };
        ViewNode {
            id,
            kind: "SplitPane".into(),
            label: Some(spec.encode().into()),
            spacing: 0.0,
            modifiers: self.model.modifiers,
            children: vec![leading, trailing, divider],
        }
    }
}

/// Horizontal split: `leading` is the logical-start pane (left in LTR), `trailing` the
/// logical-end pane (right in LTR). Both panes are required and passed by value.
#[must_use]
pub fn hsplit<L, T>(leading: L, trailing: T) -> SplitPaneView
where
    L: View + 'static,
    T: View + 'static,
{
    SplitPaneView::new(SplitOrientation::Horizontal, leading, trailing)
}

/// Vertical split: `top` is the upper pane, `bottom` the lower pane. Both required.
#[must_use]
pub fn vsplit<T, B>(top: T, bottom: B) -> SplitPaneView
where
    T: View + 'static,
    B: View + 'static,
{
    SplitPaneView::new(SplitOrientation::Vertical, top, bottom)
}

/// Dynamic-orientation escape hatch for when orientation is only known at runtime.
///
/// `leading`/`trailing` follow the horizontal convention; for `Vertical`, `leading` is the top
/// pane and `trailing` the bottom pane.
#[must_use]
pub fn split_pane<L, T>(orientation: SplitOrientation, leading: L, trailing: T) -> SplitPaneView
where
    L: View + 'static,
    T: View + 'static,
{
    SplitPaneView::new(orientation, leading, trailing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Text;

    fn kinds(node: &ViewNode) -> Vec<&str> {
        node.children.iter().map(|c| c.kind.as_str()).collect()
    }

    #[test]
    fn hsplit_emits_two_panes_and_a_divider() {
        let mut next = 1;
        let node = hsplit(Text::new("left"), Text::new("right")).into_node(&mut next);
        assert_eq!(node.kind, "SplitPane");
        assert_eq!(node.children.len(), 3);
        assert_eq!(kinds(&node), vec!["Text", "Text", "SplitDivider"]);
    }

    #[test]
    fn vsplit_sets_vertical_orientation() {
        let mut next = 1;
        let node = vsplit(Text::new("top"), Text::new("bottom")).into_node(&mut next);
        let spec = SplitSpec::decode(node.label.as_deref().unwrap()).unwrap();
        assert_eq!(spec.orientation, SplitOrientation::Vertical);
    }

    #[test]
    fn split_pane_honors_runtime_orientation() {
        let mut next = 1;
        let node = split_pane(SplitOrientation::Vertical, Text::new("a"), Text::new("b"))
            .into_node(&mut next);
        let spec = SplitSpec::decode(node.label.as_deref().unwrap()).unwrap();
        assert_eq!(spec.orientation, SplitOrientation::Vertical);
    }

    #[test]
    fn ratio_defaults_to_half_and_clamps() {
        let mut next = 1;
        let node = hsplit(Text::new("a"), Text::new("b")).into_node(&mut next);
        let spec = SplitSpec::decode(node.label.as_deref().unwrap()).unwrap();
        assert!((spec.ratio - 0.5).abs() < 1e-6);

        let mut next = 1;
        let node = hsplit(Text::new("a"), Text::new("b"))
            .ratio(0.99)
            .into_node(&mut next);
        let spec = SplitSpec::decode(node.label.as_deref().unwrap()).unwrap();
        assert!((spec.ratio - 0.9).abs() < 1e-6, "clamped to max_ratio 0.9");
    }

    #[test]
    fn divider_style_defaults() {
        let style = DividerStyle::default();
        assert_eq!(style.thickness, 1.0);
        assert_eq!(style.handle, 8.0);
    }

    #[test]
    fn handle_never_smaller_than_thickness() {
        let mut next = 1;
        let node = hsplit(Text::new("a"), Text::new("b"))
            .divider(DividerStyle {
                thickness: 6.0,
                handle: 2.0,
            })
            .into_node(&mut next);
        let spec = SplitSpec::decode(node.label.as_deref().unwrap()).unwrap();
        assert!(spec.handle >= spec.thickness);
    }

    #[test]
    fn spec_round_trips_and_is_byte_stable() {
        let spec = SplitSpec {
            orientation: SplitOrientation::Horizontal,
            ratio: 0.333_333,
            min_ratio: 0.1,
            max_ratio: 0.9,
            collapsed: false,
            thickness: 1.0,
            handle: 8.0,
            leading_min: 160.0,
            trailing_min: 240.0,
            keyboard_step: 0.02,
        };
        let encoded = spec.encode();
        assert_eq!(encoded, spec.encode(), "encoding is deterministic");
        let decoded = SplitSpec::decode(&encoded).unwrap();
        assert_eq!(decoded.encode(), encoded, "round-trip is byte-stable");
        assert_eq!(decoded.orientation, SplitOrientation::Horizontal);
        assert_eq!(decoded.leading_min, 160.0);
        assert_eq!(decoded.trailing_min, 240.0);
    }

    #[test]
    fn model_drag_by_clamps_to_bounds() {
        let mut split = SplitPane::new(SplitOrientation::Horizontal, 0.5).bounds(0.2, 0.8);
        split.drag_by(500.0, 1000.0);
        assert!((split.ratio - 0.8).abs() < 1e-4);
    }
}
