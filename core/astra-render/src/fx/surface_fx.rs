//! Rich compositing, border, gradient, mask, and vector path types for [`crate::DrawCommand`].

use serde::{Deserialize, Serialize};

use crate::display_list::{ColorRgba, Rect};

/// Porter-Duff / CSS-style blend mode applied when compositing a layer or draw primitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    PlusLighter,
}

/// Color stop for multi-stop linear, radial, and conic gradients.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// Normalized stop position in `0.0..=1.0`.
    pub offset: f32,
    pub color: ColorRgba,
}

impl GradientStop {
    #[must_use]
    pub const fn new(offset: f32, color: ColorRgba) -> Self {
        Self { offset, color }
    }
}

/// Per-side border width and color (for top-edge 1px specular highlights and asymmetric dividers).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BorderEdges {
    pub top: (f32, ColorRgba),
    pub right: (f32, ColorRgba),
    pub bottom: (f32, ColorRgba),
    pub left: (f32, ColorRgba),
}

impl BorderEdges {
    /// Creates uniform borders across all four sides.
    #[must_use]
    pub const fn uniform(width: f32, color: ColorRgba) -> Self {
        let side = (width, color);
        Self {
            top: side,
            right: side,
            bottom: side,
            left: side,
        }
    }

    /// Creates a subtle specular card border with a brighter top edge.
    #[must_use]
    pub const fn specular(width: f32, top_color: ColorRgba, other_color: ColorRgba) -> Self {
        Self {
            top: (width, top_color),
            right: (width, other_color),
            bottom: (width, other_color),
            left: (width, other_color),
        }
    }
}

/// Fill rule for arbitrary vector paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FillRule {
    #[default]
    NonZero,
    EvenOdd,
}

/// Line cap style for stroked vector paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StrokeCap {
    Butt,
    #[default]
    Round,
    Square,
}

/// Line join style for stroked vector paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum StrokeJoin {
    Miter,
    #[default]
    Round,
    Bevel,
}

/// Single segment command in a [`VectorPath`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo { cx: f32, cy: f32, x: f32, y: f32 },
    CubicTo {
        c1x: f32,
        c1y: f32,
        c2x: f32,
        c2y: f32,
        x: f32,
        y: f32,
    },
    Close,
}

/// Retained multi-segment vector path for GPU icons, charts, checkmarks, and custom shapes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VectorPath {
    pub commands: Vec<PathCmd>,
}

impl VectorPath {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.commands.push(PathCmd::MoveTo(x, y));
        self
    }

    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Self {
        self.commands.push(PathCmd::LineTo(x, y));
        self
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Self {
        self.commands.push(PathCmd::QuadTo { cx, cy, x, y });
        self
    }

    pub fn cubic_to(
        &mut self,
        c1x: f32,
        c1y: f32,
        c2x: f32,
        c2y: f32,
        x: f32,
        y: f32,
    ) -> &mut Self {
        self.commands.push(PathCmd::CubicTo {
            c1x,
            c1y,
            c2x,
            c2y,
            x,
            y,
        });
        self
    }

    pub fn close(&mut self) -> &mut Self {
        self.commands.push(PathCmd::Close);
        self
    }

    /// Computes a conservative axis-aligned bounding box over all control points.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut expand = |x: f32, y: f32| {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        };
        for cmd in &self.commands {
            match *cmd {
                PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => expand(x, y),
                PathCmd::QuadTo { cx, cy, x, y } => {
                    expand(cx, cy);
                    expand(x, y);
                }
                PathCmd::CubicTo {
                    c1x,
                    c1y,
                    c2x,
                    c2y,
                    x,
                    y,
                } => {
                    expand(c1x, c1y);
                    expand(c2x, c2y);
                    expand(x, y);
                }
                PathCmd::Close => {}
            }
        }
        if min_x.is_finite() && min_y.is_finite() {
            Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        } else {
            None
        }
    }

    /// Flattens curves into line segments suitable for backends without native curve shaders.
    #[must_use]
    pub fn flatten(&self, curve_steps: usize) -> Vec<((f32, f32), (f32, f32))> {
        let steps = curve_steps.max(1);
        let mut out = Vec::new();
        let mut cur = (0.0_f32, 0.0_f32);
        let mut start = cur;
        for cmd in &self.commands {
            match *cmd {
                PathCmd::MoveTo(x, y) => {
                    cur = (x, y);
                    start = cur;
                }
                PathCmd::LineTo(x, y) => {
                    out.push((cur, (x, y)));
                    cur = (x, y);
                }
                PathCmd::QuadTo { cx, cy, x, y } => {
                    let p0 = cur;
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let mt = 1.0 - t;
                        let next = (
                            mt * mt * p0.0 + 2.0 * mt * t * cx + t * t * x,
                            mt * mt * p0.1 + 2.0 * mt * t * cy + t * t * y,
                        );
                        out.push((cur, next));
                        cur = next;
                    }
                }
                PathCmd::CubicTo {
                    c1x,
                    c1y,
                    c2x,
                    c2y,
                    x,
                    y,
                } => {
                    let p0 = cur;
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let mt = 1.0 - t;
                        let next = (
                            mt * mt * mt * p0.0
                                + 3.0 * mt * mt * t * c1x
                                + 3.0 * mt * t * t * c2x
                                + t * t * t * x,
                            mt * mt * mt * p0.1
                                + 3.0 * mt * mt * t * c1y
                                + 3.0 * mt * t * t * c2y
                                + t * t * t * y,
                        );
                        out.push((cur, next));
                        cur = next;
                    }
                }
                PathCmd::Close => {
                    if cur != start {
                        out.push((cur, start));
                        cur = start;
                    }
                }
            }
        }
        out
    }
}

/// Translates every point in a [`VectorPath`] by `(dx, dy)`.
#[must_use]
pub fn translate_path(path: &VectorPath, dx: f32, dy: f32) -> VectorPath {
    let commands = path
        .commands
        .iter()
        .map(|&cmd| match cmd {
            PathCmd::MoveTo(x, y) => PathCmd::MoveTo(x + dx, y + dy),
            PathCmd::LineTo(x, y) => PathCmd::LineTo(x + dx, y + dy),
            PathCmd::QuadTo { cx, cy, x, y } => PathCmd::QuadTo {
                cx: cx + dx,
                cy: cy + dy,
                x: x + dx,
                y: y + dy,
            },
            PathCmd::CubicTo {
                c1x,
                c1y,
                c2x,
                c2y,
                x,
                y,
            } => PathCmd::CubicTo {
                c1x: c1x + dx,
                c1y: c1y + dy,
                c2x: c2x + dx,
                c2y: c2y + dy,
                x: x + dx,
                y: y + dy,
            },
            PathCmd::Close => PathCmd::Close,
        })
        .collect();
    VectorPath { commands }
}

/// Samples a slice of [`GradientStop`]s at normalized position `t` using Oklab blending.
#[must_use]
pub fn sample_gradient_stops(stops: &[GradientStop], t: f32) -> ColorRgba {
    let t = t.clamp(0.0, 1.0);
    if stops.is_empty() {
        return ColorRgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }
    if stops.len() == 1 || t <= stops[0].offset {
        return stops[0].color;
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b.offset {
            let span = (b.offset - a.offset).max(1e-6);
            let local_t = ((t - a.offset) / span).clamp(0.0, 1.0);
            return crate::oklab::lerp_oklab(a.color, b.color, local_t);
        }
    }
    stops[stops.len() - 1].color
}
