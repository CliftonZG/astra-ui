#![forbid(unsafe_code)]

//! Opt-in rich media, lightweight SVG path rendering, and variable font descriptors.
//!
//! All rendering uses Astra's retained `DisplayList` (`DrawCommand::Line`,
//! `DrawCommand::CubicBezier`) and `canvas_view` / `image_view`, so widgets work
//! identically across `wgpu`, Metal, and software backends with zero unsafe code
//! and zero extra dependencies.

use crate::prelude::*;
use crate::ui_widgets::rich_widgets::ImageFit;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

fn rgba(c: [f32; 4]) -> ColorRgba {
    ColorRgba {
        r: c[0].clamp(0.0, 1.0),
        g: c[1].clamp(0.0, 1.0),
        b: c[2].clamp(0.0, 1.0),
        a: c[3].clamp(0.0, 1.0),
    }
}

fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

// ---------------------------------------------------------------------------
// Rich Media: Video Surface State & Editorial Video Hero
// ---------------------------------------------------------------------------

/// Playback state for a reactive video surface or ambient hero loop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSurfaceState {
    pub playing: bool,
    pub looping: bool,
    pub muted: bool,
    pub position_secs: f32,
    pub duration_secs: f32,
}

impl Default for VideoSurfaceState {
    fn default() -> Self {
        Self {
            playing: false,
            looping: true,
            muted: true,
            position_secs: 0.0,
            duration_secs: 0.0,
        }
    }
}

impl VideoSurfaceState {
    /// Creates an ambient looping muted video state starting at `0.0` seconds.
    #[must_use]
    pub fn new(duration_secs: f32) -> Self {
        Self {
            playing: true,
            looping: true,
            muted: true,
            position_secs: 0.0,
            duration_secs: sanitize_f32(duration_secs, 0.0).max(0.0),
        }
    }

    /// Toggles playback between playing and paused.
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
    }

    /// Returns normalized playback progress in `0.0..=1.0`.
    #[must_use]
    pub fn progress(&self) -> f32 {
        if !self.duration_secs.is_finite()
            || self.duration_secs <= 0.0
            || !self.position_secs.is_finite()
        {
            return 0.0;
        }
        (self.position_secs / self.duration_secs).clamp(0.0, 1.0)
    }

    /// Advances playback position by `dt_secs` when playing, wrapping if `looping`.
    pub fn advance(&mut self, dt_secs: f32) {
        if !self.playing || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return;
        }
        let next = sanitize_f32(self.position_secs, 0.0) + dt_secs;
        if self.duration_secs.is_finite() && self.duration_secs > 0.0 {
            if self.looping {
                self.position_secs = next.rem_euclid(self.duration_secs);
            } else if next >= self.duration_secs {
                self.position_secs = self.duration_secs;
                self.playing = false;
            } else {
                self.position_secs = next;
            }
        } else {
            self.position_secs = next.max(0.0);
        }
    }
}

/// Editorial full-bleed video hero with `ImageFit::Cover` frame, readability scrim,
/// foreground overlay slot, and an accessible bottom-right pause/play control pill
/// (inspired by Loewe / Design Google).
pub fn video_hero(
    theme: &ThemeTokens,
    texture_id: u64,
    width: f32,
    height: f32,
    playing: bool,
    on_toggle_play: impl FnMut() + 'static,
    overlay: impl View,
) -> impl View {
    let (pill_label, a11y_label, dot_color) = if playing {
        ("Pause", "Pause background video", theme.accent)
    } else {
        ("Play", "Play background video", with_alpha(theme.border(), 0.90))
    };

    let control_pill = container(
        row![6.0;
            dot(6.0).background(dot_color),
            txt!("{}", pill_label).font_size(11.0).bold(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 6.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(theme.surface, 0.78))
    .frosted_glass(12.0)
    .border(1.0, with_alpha(theme.border(), 0.85))
    .role(SemanticsRoleTag::Button)
    .a11y_label(a11y_label)
    .on_click(on_toggle_play);

    container(
        zstack()
            .push(image_view(texture_id, width, height).fit(ImageFit::Cover))
            .push(
                linear_gradient_fill(
                    180.0,
                    [0.03, 0.04, 0.07, 0.14],
                    [0.03, 0.04, 0.07, 0.86],
                )
                .rounded(theme.radius_lg()),
            )
            .push(
                col![12.0;
                    container(overlay).pad(20.0).fill_width(),
                    spacer(),
                    container(
                        row![0.0;
                            spacer(),
                            control_pill,
                        ]
                        .align_items(CrossAlign::Center)
                        .fill_width(),
                    )
                    .pad_xy(16.0, 14.0)
                    .fill_width(),
                ]
                .fill_width()
                .fill_height(),
            ),
    )
    .rounded(theme.radius_lg())
    .border(1.0, with_alpha(theme.border(), 0.75))
    .fill_width()
}

// ---------------------------------------------------------------------------
// Lightweight SVG Path `d` Parser & Portable Canvas Renderer
// ---------------------------------------------------------------------------

/// Normalized absolute segment produced by [`parse_svg_path`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SvgSegment {
    MoveTo { x: f32, y: f32 },
    LineTo { x: f32, y: f32 },
    CubicTo {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
    },
    QuadTo {
        x1: f32,
        y1: f32,
        x: f32,
        y: f32,
    },
    Close,
}

#[derive(Debug, Clone, Copy)]
enum PathToken {
    Cmd(u8),
    Num(f32),
}

fn read_number_token(bytes: &[u8], i: &mut usize) -> Option<f32> {
    let start = *i;
    if *i < bytes.len() && matches!(bytes[*i], b'+' | b'-') {
        *i += 1;
    }
    let mut seen_digit = false;
    let mut seen_dot = false;
    while *i < bytes.len() {
        match bytes[*i] {
            b'0'..=b'9' => {
                seen_digit = true;
                *i += 1;
            }
            b'.' if !seen_dot => {
                seen_dot = true;
                *i += 1;
            }
            _ => break,
        }
    }
    if !seen_digit {
        *i = start;
        return None;
    }
    consume_exponent(bytes, i);
    let slice = std::str::from_utf8(&bytes[start..*i]).ok()?;
    let value = slice.parse::<f32>().ok()?;
    value.is_finite().then_some(value)
}

fn consume_exponent(bytes: &[u8], i: &mut usize) {
    if *i >= bytes.len() || !matches!(bytes[*i], b'e' | b'E') {
        return;
    }
    let save = *i;
    *i += 1;
    if *i < bytes.len() && matches!(bytes[*i], b'+' | b'-') {
        *i += 1;
    }
    let exp_digits_start = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i == exp_digits_start {
        *i = save;
    }
}

fn tokenize_svg_path(d: &str) -> Vec<PathToken> {
    let bytes = d.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
        } else if b.is_ascii_alphabetic() {
            tokens.push(PathToken::Cmd(b));
            i += 1;
        } else if let Some(num) = read_number_token(bytes, &mut i) {
            tokens.push(PathToken::Num(num));
        } else {
            i += 1;
        }
    }
    tokens
}

struct PathParser<'a> {
    tokens: &'a [PathToken],
    idx: usize,
    cur: (f32, f32),
    start: (f32, f32),
    out: Vec<SvgSegment>,
}

impl<'a> PathParser<'a> {
    fn new(tokens: &'a [PathToken]) -> Self {
        Self {
            tokens,
            idx: 0,
            cur: (0.0, 0.0),
            start: (0.0, 0.0),
            out: Vec::new(),
        }
    }

    fn next_num(&mut self) -> Option<f32> {
        match self.tokens.get(self.idx) {
            Some(PathToken::Num(v)) => {
                self.idx += 1;
                Some(*v)
            }
            _ => None,
        }
    }

    fn next_pair(&mut self) -> Option<(f32, f32)> {
        let x = self.next_num()?;
        let y = self.next_num()?;
        Some((x, y))
    }

    fn resolve(&self, pt: (f32, f32), relative: bool) -> (f32, f32) {
        if relative {
            (self.cur.0 + pt.0, self.cur.1 + pt.1)
        } else {
            pt
        }
    }

    fn parse_move(&mut self, relative: bool) {
        if let Some(pt) = self.next_pair() {
            let abs = self.resolve(pt, relative);
            self.cur = abs;
            self.start = abs;
            self.out.push(SvgSegment::MoveTo { x: abs.0, y: abs.1 });
            // Subsequent coordinate pairs after M/m are implicit L/l commands per SVG spec.
            self.parse_line(relative);
        }
    }

    fn parse_line(&mut self, relative: bool) {
        while let Some(pt) = self.next_pair() {
            let abs = self.resolve(pt, relative);
            self.cur = abs;
            self.out.push(SvgSegment::LineTo { x: abs.0, y: abs.1 });
        }
    }

    fn parse_horizontal(&mut self, relative: bool) {
        while let Some(x) = self.next_num() {
            let abs_x = if relative { self.cur.0 + x } else { x };
            self.cur.0 = abs_x;
            self.out.push(SvgSegment::LineTo {
                x: abs_x,
                y: self.cur.1,
            });
        }
    }

    fn parse_vertical(&mut self, relative: bool) {
        while let Some(y) = self.next_num() {
            let abs_y = if relative { self.cur.1 + y } else { y };
            self.cur.1 = abs_y;
            self.out.push(SvgSegment::LineTo {
                x: self.cur.0,
                y: abs_y,
            });
        }
    }

    fn parse_cubic(&mut self, relative: bool) {
        while let (Some(p1), Some(p2), Some(p3)) =
            (self.next_pair(), self.next_pair(), self.next_pair())
        {
            let a1 = self.resolve(p1, relative);
            let a2 = self.resolve(p2, relative);
            let a3 = self.resolve(p3, relative);
            self.cur = a3;
            self.out.push(SvgSegment::CubicTo {
                x1: a1.0,
                y1: a1.1,
                x2: a2.0,
                y2: a2.1,
                x: a3.0,
                y: a3.1,
            });
        }
    }

    fn parse_quad(&mut self, relative: bool) {
        while let (Some(p1), Some(p2)) = (self.next_pair(), self.next_pair()) {
            let a1 = self.resolve(p1, relative);
            let a2 = self.resolve(p2, relative);
            self.cur = a2;
            self.out.push(SvgSegment::QuadTo {
                x1: a1.0,
                y1: a1.1,
                x: a2.0,
                y: a2.1,
            });
        }
    }

    fn parse_close(&mut self) {
        self.cur = self.start;
        self.out.push(SvgSegment::Close);
    }

    fn dispatch(&mut self, cmd: u8) {
        match cmd {
            b'M' => self.parse_move(false),
            b'm' => self.parse_move(true),
            b'L' => self.parse_line(false),
            b'l' => self.parse_line(true),
            b'H' => self.parse_horizontal(false),
            b'h' => self.parse_horizontal(true),
            b'V' => self.parse_vertical(false),
            b'v' => self.parse_vertical(true),
            b'C' => self.parse_cubic(false),
            b'c' => self.parse_cubic(true),
            b'Q' => self.parse_quad(false),
            b'q' => self.parse_quad(true),
            b'Z' | b'z' => self.parse_close(),
            _ => {}
        }
    }
}

/// Parses an SVG path `d` attribute string into normalized absolute [`SvgSegment`]s.
///
/// Supports `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `Q/q`, and `Z/z`, including implicit
/// repeated coordinate tuples and compact sign/decimal separators.
#[must_use]
pub fn parse_svg_path(d: &str) -> Vec<SvgSegment> {
    let tokens = tokenize_svg_path(d);
    let mut parser = PathParser::new(&tokens);
    while let Some(&tok) = parser.tokens.get(parser.idx) {
        parser.idx += 1;
        if let PathToken::Cmd(cmd) = tok {
            parser.dispatch(cmd);
        }
    }
    parser.out
}

fn quad_to_cubic(p0: (f32, f32), q1: (f32, f32), p2: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let c1 = (
        p0.0 + (2.0 / 3.0) * (q1.0 - p0.0),
        p0.1 + (2.0 / 3.0) * (q1.1 - p0.1),
    );
    let c2 = (
        p2.0 + (2.0 / 3.0) * (q1.0 - p2.0),
        p2.1 + (2.0 / 3.0) * (q1.1 - p2.1),
    );
    (c1, c2)
}

fn emit_svg_segments(
    segments: &[SvgSegment],
    rect: Rect,
    stroke_width: f32,
    color: ColorRgba,
    dl: &mut DisplayList,
) {
    let mut cur = (rect.x, rect.y);
    let mut start = cur;
    let mut has_current = false;

    for &seg in segments {
        match seg {
            SvgSegment::MoveTo { x, y } => {
                cur = (rect.x + x, rect.y + y);
                start = cur;
                has_current = true;
            }
            SvgSegment::LineTo { x, y } => {
                let next = (rect.x + x, rect.y + y);
                if has_current {
                    dl.push(DrawCommand::Line {
                        start: cur,
                        end: next,
                        width: stroke_width,
                        color,
                    });
                }
                cur = next;
                has_current = true;
            }
            SvgSegment::CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let p1 = (rect.x + x1, rect.y + y1);
                let p2 = (rect.x + x2, rect.y + y2);
                let p3 = (rect.x + x, rect.y + y);
                if has_current {
                    dl.push(DrawCommand::CubicBezier {
                        p0: cur,
                        p1,
                        p2,
                        p3,
                        width: stroke_width,
                        color,
                    });
                }
                cur = p3;
                has_current = true;
            }
            SvgSegment::QuadTo { x1, y1, x, y } => {
                let q1 = (rect.x + x1, rect.y + y1);
                let p2 = (rect.x + x, rect.y + y);
                if has_current {
                    let (c1, c2) = quad_to_cubic(cur, q1, p2);
                    dl.push(DrawCommand::CubicBezier {
                        p0: cur,
                        p1: c1,
                        p2: c2,
                        p3: p2,
                        width: stroke_width,
                        color,
                    });
                }
                cur = p2;
                has_current = true;
            }
            SvgSegment::Close => {
                let dx = (cur.0 - start.0).abs();
                let dy = (cur.1 - start.1).abs();
                if has_current && (dx > f32::EPSILON || dy > f32::EPSILON) {
                    dl.push(DrawCommand::Line {
                        start: cur,
                        end: start,
                        width: stroke_width,
                        color,
                    });
                }
                cur = start;
            }
        }
    }
}

/// Renders an SVG path `d` string via `canvas_view` using [`DrawCommand::Line`] and
/// [`DrawCommand::CubicBezier`], portable across wgpu, Metal, and software renderers.
pub fn svg_view(
    id: impl Into<String>,
    width: f32,
    height: f32,
    path_d: &str,
    stroke_width: f32,
    color: [f32; 4],
) -> impl View {
    let segments = parse_svg_path(path_d);
    let stroke = sanitize_f32(stroke_width, 1.5).max(0.5);
    let col = rgba(color);
    canvas_view(
        id,
        sanitize_f32(width, 0.0).max(0.0),
        sanitize_f32(height, 0.0).max(0.0),
        move |rect: Rect, dl: &mut DisplayList| {
            emit_svg_segments(&segments, rect, stroke, col, dl);
        },
    )
}

// ---------------------------------------------------------------------------
// Variable Font Descriptors
// ---------------------------------------------------------------------------

/// OpenType variable font axis settings (`wght`, `slnt`, `wdth`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontVariation {
    /// Weight axis (`1.0..=1000.0`, default `400.0`).
    pub wght: f32,
    /// Slant axis in degrees (`-90.0..=90.0`, default `0.0`).
    pub slnt: f32,
    /// Width axis percentage (`25.0..=200.0`, default `100.0`).
    pub wdth: f32,
}

impl Default for FontVariation {
    fn default() -> Self {
        Self {
            wght: 400.0,
            slnt: 0.0,
            wdth: 100.0,
        }
    }
}

impl FontVariation {
    /// Creates a new variable font axis tuple.
    #[must_use]
    pub const fn new(wght: f32, slnt: f32, wdth: f32) -> Self {
        Self { wght, slnt, wdth }
    }

    /// Returns a copy with all axes sanitized and clamped to standard OpenType ranges.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            wght: sanitize_f32(self.wght, 400.0).clamp(1.0, 1000.0),
            slnt: sanitize_f32(self.slnt, 0.0).clamp(-90.0, 90.0),
            wdth: sanitize_f32(self.wdth, 100.0).clamp(25.0, 200.0),
        }
    }

    /// Editorial display weight preset for Inter Display.
    #[must_use]
    pub const fn inter_display() -> Self {
        Self {
            wght: 650.0,
            slnt: 0.0,
            wdth: 100.0,
        }
    }

    /// Expressive wide heavy hero preset for Roboto Flex.
    #[must_use]
    pub const fn roboto_flex_hero() -> Self {
        Self {
            wght: 800.0,
            slnt: -4.0,
            wdth: 112.0,
        }
    }
}

/// Descriptor for a custom or variable font face loaded into an Astra application.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomFontSpec {
    pub family: String,
    pub bytes_len: usize,
    pub variation: FontVariation,
}

impl CustomFontSpec {
    /// Creates a custom font descriptor with clamped variation axes.
    #[must_use]
    pub fn new(family: impl Into<String>, bytes_len: usize, variation: FontVariation) -> Self {
        Self {
            family: family.into(),
            bytes_len,
            variation: variation.clamped(),
        }
    }

    /// Preset descriptor for Inter Display editorial headlines.
    #[must_use]
    pub fn inter_display() -> Self {
        Self {
            family: "Inter Display".to_string(),
            bytes_len: 0,
            variation: FontVariation::inter_display(),
        }
    }

    /// Preset descriptor for Roboto Flex kinetic hero typography.
    #[must_use]
    pub fn roboto_flex_hero() -> Self {
        Self {
            family: "Roboto Flex".to_string(),
            bytes_len: 0,
            variation: FontVariation::roboto_flex_hero(),
        }
    }

    /// Attaches the byte length of the backing font buffer.
    #[must_use]
    pub const fn with_bytes_len(mut self, bytes_len: usize) -> Self {
        self.bytes_len = bytes_len;
        self
    }

    /// Overrides the variable font axes (sanitized & clamped).
    #[must_use]
    pub fn with_variation(mut self, variation: FontVariation) -> Self {
        self.variation = variation.clamped();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_path_parses_absolute_m_l_h_v_z() {
        let segs = parse_svg_path("M 0 0 L 10 0 H 20 V 15 Z");
        assert_eq!(
            segs,
            vec![
                SvgSegment::MoveTo { x: 0.0, y: 0.0 },
                SvgSegment::LineTo { x: 10.0, y: 0.0 },
                SvgSegment::LineTo { x: 20.0, y: 0.0 },
                SvgSegment::LineTo { x: 20.0, y: 15.0 },
                SvgSegment::Close,
            ]
        );
    }

    #[test]
    fn svg_path_parses_relative_commands_and_implicit_lineto() {
        let segs = parse_svg_path("m 4 6 6 0 h 5 v -2 l -3 4 z");
        assert_eq!(
            segs,
            vec![
                SvgSegment::MoveTo { x: 4.0, y: 6.0 },
                SvgSegment::LineTo { x: 10.0, y: 6.0 },
                SvgSegment::LineTo { x: 15.0, y: 6.0 },
                SvgSegment::LineTo { x: 15.0, y: 4.0 },
                SvgSegment::LineTo { x: 12.0, y: 8.0 },
                SvgSegment::Close,
            ]
        );
    }

    #[test]
    fn svg_path_parses_cubic_and_quadratic_beziers() {
        let segs = parse_svg_path("M0,0 C10,0 10,20 20,20 q5,-10 10,0");
        assert_eq!(
            segs,
            vec![
                SvgSegment::MoveTo { x: 0.0, y: 0.0 },
                SvgSegment::CubicTo {
                    x1: 10.0,
                    y1: 0.0,
                    x2: 10.0,
                    y2: 20.0,
                    x: 20.0,
                    y: 20.0,
                },
                SvgSegment::QuadTo {
                    x1: 25.0,
                    y1: 10.0,
                    x: 30.0,
                    y: 20.0,
                },
            ]
        );
    }

    #[test]
    fn svg_emit_produces_line_and_cubic_bezier_commands() {
        let segs = parse_svg_path("M 0 0 L 10 0 Q 15 10 20 0 C 25 5 25 15 20 20 Z");
        let mut dl = DisplayList::new();
        let col = ColorRgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        emit_svg_segments(&segs, Rect::new(5.0, 5.0, 40.0, 40.0), 2.0, col, &mut dl);

        let lines = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::Line { .. }))
            .count();
        let cubics = dl
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::CubicBezier { .. }))
            .count();
        assert_eq!(lines, 2, "expected initial LineTo + Close segment");
        assert_eq!(cubics, 2, "expected elevated QuadTo + CubicTo");
    }

    #[test]
    fn video_surface_state_toggle_progress_and_loop() {
        let mut state = VideoSurfaceState::new(10.0);
        assert!(state.playing);
        assert!(state.looping);
        assert!(state.muted);
        assert!((state.progress() - 0.0).abs() < f32::EPSILON);

        state.advance(4.0);
        assert!((state.progress() - 0.4).abs() < 1e-5);

        state.advance(8.0);
        assert!((state.position_secs - 2.0).abs() < 1e-5);

        state.toggle_play();
        assert!(!state.playing);
        state.advance(3.0);
        assert!((state.position_secs - 2.0).abs() < 1e-5);

        let zero = VideoSurfaceState::default();
        assert!((zero.progress() - 0.0).abs() < f32::EPSILON);
    }

    #[test]
    fn font_variation_clamping_and_presets() {
        let clamped = FontVariation::new(1500.0, -120.0, f32::NAN).clamped();
        assert!((clamped.wght - 1000.0).abs() < f32::EPSILON);
        assert!((clamped.slnt - (-90.0)).abs() < f32::EPSILON);
        assert!((clamped.wdth - 100.0).abs() < f32::EPSILON);

        let inter = CustomFontSpec::inter_display().with_bytes_len(262_144);
        assert_eq!(inter.family, "Inter Display");
        assert_eq!(inter.bytes_len, 262_144);
        assert!((inter.variation.wght - 650.0).abs() < f32::EPSILON);

        let flex = CustomFontSpec::roboto_flex_hero();
        assert_eq!(flex.family, "Roboto Flex");
        assert!(flex.variation.wght >= 800.0);
        assert!(flex.variation.wdth > 100.0);
    }

    #[test]
    fn video_hero_and_svg_view_mount_and_render() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let view = col![12.0;
            video_hero(
                &theme,
                42,
                640.0,
                360.0,
                true,
                || {},
                txt!("Editorial Hero").font_size(24.0).bold(),
            ),
            svg_view(
                "__test_media_svg_icon",
                32.0,
                32.0,
                "M 4 16 L 16 4 L 28 16 Z",
                2.0,
                [1.0, 1.0, 1.0, 1.0],
            ),
        ];
        let stats = app.mount_and_render(
            view,
            Constraints {
                max_width: 720.0,
                max_height: 500.0,
            },
        );
        assert!(stats.layouts_recomputed > 0);
        assert!(!app.display_list().commands.is_empty());
    }
}
