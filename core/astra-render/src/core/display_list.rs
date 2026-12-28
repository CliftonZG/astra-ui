//! Retained display-list commands and paint node definitions.

use serde::{Deserialize, Serialize};

/// Axis-aligned rectangle in logical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Computes the union bounding box of two rectangles.
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = (self.x + self.width).max(other.x + other.width);
        let max_y = (self.y + self.height).max(other.y + other.height);
        Self::new(
            min_x,
            min_y,
            (max_x - min_x).max(0.0),
            (max_y - min_y).max(0.0),
        )
    }

    /// Returns `true` if `self` has zero or negative area.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Computes the intersection of two rectangles, returning `None` if disjoint.
    #[must_use]
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.width).min(other.x + other.width);
        let y1 = (self.y + self.height).min(other.y + other.height);
        if x1 > x0 && y1 > y0 {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }

    /// Returns `true` if `self` overlaps `other`.
    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }

    /// Expands `self` outward by `pad` logical pixels on every side.
    #[must_use]
    pub fn inflate(self, pad: f32) -> Self {
        Self::new(
            self.x - pad,
            self.y - pad,
            (self.width + pad * 2.0).max(0.0),
            (self.height + pad * 2.0).max(0.0),
        )
    }

    /// Snaps `x`, `y`, `width`, and `height` to the physical pixel grid for `scale_factor`.
    #[must_use]
    pub fn snap_to_pixel(self, scale_factor: f32) -> Self {
        let scale = crate::PixelScale::new(scale_factor, 1.).factor();
        Self::new(
            (self.x * scale).round() / scale,
            (self.y * scale).round() / scale,
            (self.width * scale).round() / scale,
            (self.height * scale).round() / scale,
        )
    }

    /// Returns a copy of `self` translated by `(dx, dy)` logical pixels.
    #[must_use]
    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }
}

/// Logical thickness of a single physical pixel at the effective display scale.
#[must_use]
pub fn hairline_width(scale_factor: f32) -> f32 {
    1.0 / crate::PixelScale::new(scale_factor, 1.).factor()
}

/// Premultiplied-ready RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    /// Returns a copy of `self` with its alpha channel multiplied by `opacity` (`0.0..=1.0`).
    #[must_use]
    pub fn scale_alpha(self, opacity: f32) -> Self {
        Self {
            a: (self.a * opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0),
            ..self
        }
    }
}

/// Font family, weight, and slant variant for styled text draw commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TextWeightStyle {
    #[default]
    Sans,
    SansMedium,
    SansSemiBold,
    SansBold,
    Mono,
    MonoBold,
    MonoItalic,
    /// The registered display face (headings, names); renderers fall back to sans.
    Display,
}

/// Horizontal alignment of a text run within its bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Aspect-ratio scaling mode for [`DrawCommand::VideoSurface`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum VideoFit {
    /// Scales uniformly to fit entirely inside the target rectangle (letterboxed).
    #[default]
    Contain,
    /// Scales uniformly to fill the target rectangle, cropping overflow.
    Cover,
    /// Stretches to fill the target rectangle without preserving aspect ratio.
    Fill,
}

/// Ergonomic direction for [`DrawCommand::LinearGradient`] without memorizing CSS angle degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GradientDirection {
    /// Left → right (`0°`).
    Horizontal,
    /// Top → bottom (`90°`).
    Vertical,
    /// Right → left (`180°`).
    ReverseHorizontal,
    /// Bottom → top (`270°`).
    ReverseVertical,
    /// Explicit CSS angle in degrees (`0°` = left→right, `90°` = top→bottom).
    Angle(f32),
}

impl GradientDirection {
    /// Converts this direction into degrees for [`DrawCommand::LinearGradient`].
    #[must_use]
    pub const fn angle_deg(self) -> f32 {
        match self {
            Self::Horizontal => 0.0,
            Self::Vertical => 90.0,
            Self::ReverseHorizontal => 180.0,
            Self::ReverseVertical => 270.0,
            Self::Angle(deg) => deg,
        }
    }
}

/// Backend-agnostic 2D draw command recorded into a retained [`DisplayList`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DrawCommand {
    FillRect {
        rect: Rect,
        color: ColorRgba,
    },
    RoundedRect {
        rect: Rect,
        radius: f32,
        color: ColorRgba,
    },
    /// Smooth rounded linear gradient from `start_color` to `end_color` along `angle_deg` (`0°` = left→right, `90°` = top→bottom).
    /// Prefer [`DrawCommand::linear_gradient`] with [`GradientDirection`] to avoid raw angles.
    LinearGradient {
        rect: Rect,
        radius: f32,
        angle_deg: f32,
        start_color: ColorRgba,
        end_color: ColorRgba,
    },
    /// Smooth rounded radial gradient from `inner_color` at `center` (logical coords)
    /// to `outer_color` at `gradient_radius` (logical pixels).
    RadialGradient {
        rect: Rect,
        radius: f32,
        center: (f32, f32),
        gradient_radius: f32,
        inner_color: ColorRgba,
        outer_color: ColorRgba,
    },
    RoundedBorder {
        rect: Rect,
        radius: f32,
        width: f32,
        color: ColorRgba,
    },
    /// Tiered translucent/frosted/Liquid Glass backdrop surface honoring global & per-surface policy.
    BackdropSurface {
        rect: Rect,
        radius: f32,
        material: crate::effects::BackdropMaterial,
        policy: crate::effects::EffectPolicy,
    },
    Shadow {
        rect: Rect,
        radius: f32,
        blur: f32,
        color: ColorRgba,
    },
    /// Rectangle with 45-degree chamfered (cut) corners.
    ChamferRect {
        rect: Rect,
        cut: f32,
        color: ColorRgba,
    },
    /// Text run tinted with a horizontal two-stop linear gradient.
    GradientTextRun {
        rect: Rect,
        text: String,
        font_size: f32,
        start_color: ColorRgba,
        end_color: ColorRgba,
        weight: TextWeightStyle,
    },
    /// Text run rotated around `origin` by `angle_deg` (e.g. `-90.0` for vertical micro-labels).
    RotatedTextRun {
        origin: [f32; 2],
        angle_deg: f32,
        text: String,
        font_size: f32,
        color: ColorRgba,
        weight: TextWeightStyle,
    },
    /// Radial ink ripple clipped to a rounded rectangle for touch/press feedback.
    Ripple {
        rect: Rect,
        radius: f32,
        center: (f32, f32),
        ripple_radius: f32,
        color: ColorRgba,
    },
    StrokeRect {
        rect: Rect,
        width: f32,
        color: ColorRgba,
    },
    /// Crisp 1-physical-pixel axis-aligned divider or separator on any DPI.
    Hairline {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: ColorRgba,
    },
    /// Anti-aliased straight line segment with rounded caps (charts, sparklines, graph edges).
    Line {
        start: (f32, f32),
        end: (f32, f32),
        width: f32,
        color: ColorRgba,
    },
    /// Anti-aliased cubic Bézier stroke with rounded caps (Git commit-graph swimlanes, smooth curves).
    CubicBezier {
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        p3: (f32, f32),
        width: f32,
        color: ColorRgba,
    },
    /// Anti-aliased circle with optional fill and/or stroke (commit nodes, badges, status rings).
    Circle {
        center: (f32, f32),
        radius: f32,
        fill: Option<ColorRgba>,
        stroke: Option<(f32, ColorRgba)>,
    },
    TextRun {
        origin: (f32, f32),
        text: String,
        font_size: f32,
        color: ColorRgba,
    },
    /// Text run rendered with an explicit [`TextWeightStyle`] weight/family variant.
    StyledTextRun {
        origin: (f32, f32),
        text: String,
        font_size: f32,
        style: TextWeightStyle,
        color: ColorRgba,
    },
    /// Text run aligned horizontally (`Start`, `Center`, `End`) and vertically centered inside `rect`
    /// using real shaped text metrics from the active text engine.
    AlignedTextRun {
        rect: Rect,
        text: String,
        font_size: f32,
        style: TextWeightStyle,
        align: TextAlign,
        color: ColorRgba,
    },
    /// Aligned text run with explicit per-cluster letter-spacing (tracking) in logical pixels.
    TrackedTextRun {
        rect: Rect,
        text: String,
        font_size: f32,
        style: TextWeightStyle,
        align: TextAlign,
        letter_spacing: f32,
        color: ColorRgba,
    },
    /// Multi-span inline rich text run sharing one immutable [`crate::SharedText`] backing buffer.
    ///
    /// Supports per-span color, font style, rounded background/code-pill fills, and inline
    /// decorations (solid underline, diagnostic wavy squiggle, strikethrough).
    RichTextRun {
        origin: (f32, f32),
        text: crate::rich_text::SharedText,
        font_size: f32,
        default_style: TextWeightStyle,
        default_color: ColorRgba,
        spans: Vec<crate::rich_text::RichSpan>,
    },
    /// Named vector/symbolic icon tinted and fitted inside `rect`.
    Icon {
        rect: Rect,
        name: String,
        color: ColorRgba,
    },
    ImageBlit {
        rect: Rect,
        texture_id: u64,
    },
    /// Texture blit clipped to a rounded rectangle and multiplied by `tint`.
    RoundedImage {
        rect: Rect,
        radius: f32,
        texture_id: u64,
        tint: ColorRgba,
    },
    /// Video frame surface fitted into `rect`, clipped to `radius`, and blended by `opacity`.
    VideoSurface {
        rect: Rect,
        radius: f32,
        surface_id: u64,
        fit: VideoFit,
        opacity: f32,
    },
    PushClip {
        rect: Rect,
    },
    PopClip,
    PushLayer {
        layer_id: u64,
        opacity: f32,
    },
    PopLayer,
}

/// Recorded sequence of [`DrawCommand`]s for a node or composed frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub commands: Vec<DrawCommand>,
}

impl DisplayList {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, cmd: DrawCommand) {
        self.commands.push(cmd);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn clear(&mut self) {
        self.commands.clear();
    }
}

impl DrawCommand {
    /// Constructs a [`DrawCommand::LinearGradient`] using a semantic [`GradientDirection`]
    /// instead of raw degree angles.
    #[must_use]
    pub const fn linear_gradient(
        rect: Rect,
        radius: f32,
        direction: GradientDirection,
        start_color: ColorRgba,
        end_color: ColorRgba,
    ) -> Self {
        Self::LinearGradient {
            rect,
            radius,
            angle_deg: direction.angle_deg(),
            start_color,
            end_color,
        }
    }
}

/// Retained paint node caching its last recorded [`DisplayList`].
#[derive(Debug, Clone)]
pub struct PaintNode {
    pub id: u64,
    pub layer: crate::damage::LayerId,
    pub bounds: Rect,
    pub prev_bounds: Rect,
    /// Optional parent node ID for hierarchical subtree composition.
    pub parent: Option<u64>,
    /// When `true`, clips all descendant nodes to this node's bounds during composition.
    pub clip_children: bool,
    /// Local node opacity (`0.0..=1.0`, default `1.0`), multiplied down the subtree.
    pub opacity: f32,
    /// Local 2D transform (default identity), accumulated down the subtree.
    pub transform: crate::transform::Transform2D,
    /// Optional ancestor/scroll-container clip boundary enforced even for [`crate::LayerId::OVERLAY`] nodes.
    pub clip_rect: Option<Rect>,
    /// Clipped screen-space rect (`bounds ∩ clip_rect ∩ viewport`) painted in the previous frame.
    pub prev_visible_bounds: Option<Rect>,
    /// Backdrop sampling halo radius in logical pixels (non-zero for frosted / Liquid Glass overlays).
    pub backdrop_sample_radius: f32,
    pub dirty_paint: bool,
    pub cached_layer_id: Option<u64>,
    pub display_list: DisplayList,
}
