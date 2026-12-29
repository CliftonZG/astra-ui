use super::{rgba, sanitize_f32};
use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};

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

pub(super) fn emit_svg_segments(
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
    color: impl Into<astra_style_layout::Color>,
) -> impl View {
    let segments = parse_svg_path(path_d);
    let stroke = sanitize_f32(stroke_width, 1.5).max(0.5);
    let col = rgba(color.into().to_array());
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


