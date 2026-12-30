//! Anti-aliased RGBA8 CPU vector rasterizer for [`DisplayList`]s (inspired by `iced`'s `vello_cpu`).
//!
//! Renders rounded rects, borders, strokes, linear gradients, soft shadows, hairlines, clips,
//! layer opacity, and arbitrary polygons with analytic edge coverage into a plain pixel buffer.
//! Needs no GPU, so it doubles as the deterministic backend for golden-image tests.
//!
//! Colors are blended in sRGB space (as authored). Text is drawn through the optional
//! `text` feature; images and ripples are not rasterized.

use astra_render::{
    BackdropMaterial, ColorRgba, DisplayList, DrawCommand, EffectPolicy, EffectQuality, Rect,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IRect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl IRect {
    fn intersect(self, o: Self) -> Self {
        Self {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }
}

/// Straight-alpha RGBA8 framebuffer with clip, opacity, and AA shape rasterization.
#[derive(Debug, Clone)]
pub struct RgbaCanvas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    clip: IRect,
    clip_stack: Vec<IRect>,
    opacity: f32,
    opacity_stack: Vec<f32>,
}

fn coverage(dist: f32) -> f32 {
    (0.5 - dist).clamp(0.0, 1.0)
}

fn rrect_dist(px: f32, py: f32, r: Rect, radius: f32) -> f32 {
    let (hw, hh) = (r.width * 0.5, r.height * 0.5);
    let rad = radius.min(hw.min(hh)).max(0.0);
    let qx = (px - (r.x + hw)).abs() - hw + rad;
    let qy = (py - (r.y + hh)).abs() - hh + rad;
    (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - rad
}

fn rgba(c: ColorRgba) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

mod shapes;

impl RgbaCanvas {
    /// Creates a canvas filled with `background` (`RGBA8`).
    #[must_use]
    pub fn new(width: u32, height: u32, background: [u8; 4]) -> Self {
        let (w, h) = (width.max(1), height.max(1));
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            pixels.extend_from_slice(&background);
        }
        Self {
            width: w,
            height: h,
            pixels,
            clip: IRect {
                x0: 0,
                y0: 0,
                x1: w as i32,
                y1: h as i32,
            },
            clip_stack: Vec::new(),
            opacity: 1.0,
            opacity_stack: Vec::new(),
        }
    }

    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// FNV-1a hash of the pixel buffer for cheap golden comparisons.
    #[must_use]
    pub fn pixel_hash(&self) -> u64 {
        self.pixels.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    /// Counts channel values differing by more than `tolerance` against `other`.
    #[must_use]
    pub fn diff_count(&self, other: &Self, tolerance: u8) -> usize {
        if self.pixels.len() != other.pixels.len() {
            return usize::MAX;
        }
        self.pixels
            .iter()
            .zip(&other.pixels)
            .filter(|(a, b)| a.abs_diff(**b) > tolerance)
            .count()
    }

    /// Encodes the canvas as binary PPM (alpha dropped) for quick visual debugging.
    #[must_use]
    pub fn to_ppm(&self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        for px in self.pixels.as_chunks::<4>().0 {
            out.extend_from_slice(&px[..3]);
        }
        out
    }

    /// Blends one pixel with straight-alpha "over", honoring clip and layer opacity.
    pub fn blend(&mut self, x: i32, y: i32, rgb: [f32; 3], alpha: f32) {
        let c = self.clip;
        if x < c.x0 || y < c.y0 || x >= c.x1 || y >= c.y1 {
            return;
        }
        let a = (alpha * self.opacity).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let i = ((y as u32 * self.width + x as u32) * 4) as usize;
        let da = f32::from(self.pixels[i + 3]) / 255.0;
        let out_a = a + da * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for (ch, &s) in rgb.iter().enumerate() {
            let d = f32::from(self.pixels[i + ch]) / 255.0;
            let o = (s * a + d * da * (1.0 - a)) / out_a;
            self.pixels[i + ch] = (o.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        self.pixels[i + 3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }

    pub(crate) fn clipped_bounds(&self, r: Rect) -> (i32, i32, i32, i32) {
        let b = self.bounds(r, 0.0);
        (b.x0, b.y0, b.x1, b.y1)
    }

    pub(crate) fn is_unclipped_full_opacity(&self) -> bool {
        self.opacity >= 0.999
            && self.clip.x0 == 0
            && self.clip.y0 == 0
            && self.clip.x1 == self.width as i32
            && self.clip.y1 == self.height as i32
    }

    fn bounds(&self, r: Rect, pad: f32) -> IRect {
        IRect {
            x0: (r.x - pad).floor() as i32,
            y0: (r.y - pad).floor() as i32,
            x1: (r.x + r.width + pad).ceil() as i32,
            y1: (r.y + r.height + pad).ceil() as i32,
        }
        .intersect(self.clip)
    }


    /// Renders `list` at `scale`, ignoring text, images, and ripples.
    pub fn render(&mut self, list: &DisplayList, scale: f32) {
        self.render_inner(list, scale, |_, _| {});
    }

    /// Renders shapes and forwards every non-shape command to `hook` (used for text).
    pub fn render_inner(
        &mut self,
        list: &DisplayList,
        scale: f32,
        mut hook: impl FnMut(&mut Self, &DrawCommand),
    ) {
        let full = IRect {
            x0: 0,
            y0: 0,
            x1: self.width as i32,
            y1: self.height as i32,
        };
        (self.clip, self.opacity) = (full, 1.0);
        self.clip_stack.clear();
        self.opacity_stack.clear();
        let s = |r: Rect| Rect::new(r.x * scale, r.y * scale, r.width * scale, r.height * scale);
        for cmd in &list.commands {
            match cmd {
                DrawCommand::FillRect { rect, color } => {
                    self.fill_solid(s(*rect), 0.0, 0.0, *color)
                }
                DrawCommand::RoundedRect {
                    rect,
                    radius,
                    color,
                } => {
                    self.fill_solid(s(*rect), radius * scale, 0.0, *color);
                }
                DrawCommand::StrokeRect { rect, width, color } => {
                    self.fill_solid(s(*rect), 0.0, (width * scale).max(1.0), *color);
                }
                DrawCommand::RoundedBorder {
                    rect,
                    radius,
                    width,
                    color,
                } => {
                    self.fill_solid(s(*rect), radius * scale, (width * scale).max(1.0), *color);
                }
                DrawCommand::LinearGradient {
                    rect,
                    radius,
                    angle_deg,
                    start_color,
                    end_color,
                } => {
                    let r = s(*rect);
                    let (sn, cs) = angle_deg.to_radians().sin_cos();
                    let (a, b) = (rgba(*start_color), rgba(*end_color));
                    self.fill_shape(r, radius * scale, 0.0, |px, py| {
                        let (u, v) = (
                            (px - r.x) / r.width.max(1.0),
                            (py - r.y) / r.height.max(1.0),
                        );
                        let t = ((u - 0.5) * cs + (v - 0.5) * sn + 0.5).clamp(0.0, 1.0);
                        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
                    });
                }
                DrawCommand::RadialGradient {
                    rect,
                    radius,
                    center,
                    gradient_radius,
                    inner_color,
                    outer_color,
                } => {
                    let r = s(*rect);
                    let (cx, cy) = (center.0 * scale, center.1 * scale);
                    let gr = (gradient_radius * scale).max(1.0);
                    let (a, b) = (rgba(*inner_color), rgba(*outer_color));
                    self.fill_shape(r, radius * scale, 0.0, |px, py| {
                        let t = ((px - cx).hypot(py - cy) / gr).clamp(0.0, 1.0);
                        let s = t * t * (3.0 - 2.0 * t);
                        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * s)
                    });
                }
                DrawCommand::Shadow {
                    rect,
                    radius,
                    blur,
                    color,
                } => {
                    self.shadow(s(*rect), radius * scale, blur * scale, *color);
                }
                DrawCommand::Ripple {
                    rect,
                    radius,
                    center,
                    ripple_radius,
                    color,
                } => {
                    self.ripple(
                        s(*rect),
                        radius * scale,
                        (center.0 * scale, center.1 * scale),
                        ripple_radius * scale,
                        *color,
                    );
                }
                DrawCommand::Hairline {
                    x0,
                    y0,
                    x1,
                    y1,
                    color,
                } => {
                    let r = Rect::new(
                        (x0.min(*x1) * scale).floor(),
                        (y0.min(*y1) * scale).floor(),
                        ((x1 - x0).abs() * scale).max(1.0),
                        ((y1 - y0).abs() * scale).max(1.0),
                    );
                    self.fill_solid(r, 0.0, 0.0, *color);
                }
                DrawCommand::Line {
                    start,
                    end,
                    width,
                    color,
                } => {
                    self.stroke_line(
                        (start.0 * scale, start.1 * scale),
                        (end.0 * scale, end.1 * scale),
                        width * scale,
                        *color,
                    );
                }
                DrawCommand::CubicBezier {
                    p0,
                    p1,
                    p2,
                    p3,
                    width,
                    color,
                } => {
                    self.stroke_cubic_bezier(
                        (p0.0 * scale, p0.1 * scale),
                        (p1.0 * scale, p1.1 * scale),
                        (p2.0 * scale, p2.1 * scale),
                        (p3.0 * scale, p3.1 * scale),
                        width * scale,
                        *color,
                    );
                }
                DrawCommand::Circle {
                    center,
                    radius,
                    fill,
                    stroke,
                } => {
                    self.draw_circle(
                        (center.0 * scale, center.1 * scale),
                        radius * scale,
                        *fill,
                        stroke.map(|(w, c)| (w * scale, c)),
                    );
                }
                DrawCommand::BackdropSurface {
                    rect,
                    radius,
                    material,
                    ..
                } => {
                    if let BackdropMaterial::Solid { color } =
                        material.resolve_for(EffectQuality::Opaque, EffectPolicy::FollowGlobal)
                    {
                        self.fill_solid(s(*rect), radius * scale, 0.0, color);
                    }
                }
                DrawCommand::PushClip { rect } => {
                    let c = self.bounds(s(*rect), 0.0);
                    self.clip_stack.push(self.clip);
                    self.clip = c;
                }
                DrawCommand::PopClip => {
                    if let Some(prev) = self.clip_stack.pop() {
                        self.clip = prev;
                    }
                }
                DrawCommand::PushLayer { opacity, .. } => {
                    self.opacity_stack.push(self.opacity);
                    self.opacity *= opacity.clamp(0.0, 1.0);
                }
                DrawCommand::PopLayer => {
                    if let Some(prev) = self.opacity_stack.pop() {
                        self.opacity = prev;
                    }
                }
                DrawCommand::VideoSurface {
                    rect,
                    radius,
                    surface_id,
                    fit,
                    opacity,
                } => {
                    crate::video::render_video_surface(
                        self,
                        *surface_id,
                        s(*rect),
                        radius * scale,
                        *fit,
                        *opacity,
                    );
                }
                other => hook(self, other),
            }
        }
    }
}

#[cfg(test)]
mod tests;
