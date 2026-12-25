//! Zero-dependency SVG path (`d="..."`) parser and Bézier flattener for `astra-render-metal`.
//!
//! Supports `M`/`m`, `L`/`l`, `H`/`h`, `V`/`v`, `Q`/`q`, `C`/`c`, `Z`/`z` commands with
//! adaptive curve subdivision into [`PathCmd`] segments ready for
//! [`tessellate_path_fill`](crate::vector_path::tessellate_path_fill)
//! and [`tessellate_path_stroke`](crate::vector_path::tessellate_path_stroke).

use crate::vector_path::PathCmd;

/// Parsed SVG `<path>` element with optional fill and stroke styling.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgPathElement {
    pub commands: Vec<PathCmd>,
    pub fill: Option<String>,
    pub stroke: Option<String>,
    pub stroke_width: f32,
}

/// Parses an SVG path `d` attribute into flattened [`PathCmd`] segments.
///
/// Quadratic (`Q`/`q`) and cubic (`C`/`c`) Bézier curves are subdivided into `segments`
/// linear chords (clamped to `2..=64`, default `12`).
#[must_use]
pub fn parse_svg_path_d(d: &str, curve_segments: usize) -> Vec<PathCmd> {
    let segs = curve_segments.clamp(2, 64);
    let tokens = tokenize(d);
    let mut i = 0;
    let mut cmd = b'M';
    let mut cur = (0.0_f32, 0.0_f32);
    let mut start = (0.0_f32, 0.0_f32);
    let mut out = Vec::new();

    while i < tokens.len() {
        if let Token::Cmd(c) = tokens[i] {
            cmd = c;
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                out.push(PathCmd::Close);
                cur = start;
                continue;
            }
        }
        match cmd {
            b'M' | b'm' => {
                let (Some(x), Some(y)) = (next_num(&tokens, &mut i), next_num(&tokens, &mut i))
                else {
                    break;
                };
                cur = if cmd == b'm' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                start = cur;
                out.push(PathCmd::MoveTo(cur.0, cur.1));
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let (Some(x), Some(y)) = (next_num(&tokens, &mut i), next_num(&tokens, &mut i))
                else {
                    break;
                };
                cur = if cmd == b'l' {
                    (cur.0 + x, cur.1 + y)
                } else {
                    (x, y)
                };
                out.push(PathCmd::LineTo(cur.0, cur.1));
            }
            b'H' | b'h' => {
                let Some(x) = next_num(&tokens, &mut i) else {
                    break;
                };
                cur.0 = if cmd == b'h' { cur.0 + x } else { x };
                out.push(PathCmd::LineTo(cur.0, cur.1));
            }
            b'V' | b'v' => {
                let Some(y) = next_num(&tokens, &mut i) else {
                    break;
                };
                cur.1 = if cmd == b'v' { cur.1 + y } else { y };
                out.push(PathCmd::LineTo(cur.0, cur.1));
            }
            b'Q' | b'q' => {
                let (Some(cx), Some(cy), Some(x), Some(y)) = (
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                ) else {
                    break;
                };
                let (p0, p1, p2) = if cmd == b'q' {
                    (cur, (cur.0 + cx, cur.1 + cy), (cur.0 + x, cur.1 + y))
                } else {
                    (cur, (cx, cy), (x, y))
                };
                for s in 1..=segs {
                    let t = s as f32 / segs as f32;
                    let mt = 1.0 - t;
                    let px = mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0;
                    let py = mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1;
                    out.push(PathCmd::LineTo(px, py));
                }
                cur = p2;
            }
            b'C' | b'c' => {
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                    next_num(&tokens, &mut i),
                ) else {
                    break;
                };
                let (p0, p1, p2, p3) = if cmd == b'c' {
                    (
                        cur,
                        (cur.0 + x1, cur.1 + y1),
                        (cur.0 + x2, cur.1 + y2),
                        (cur.0 + x, cur.1 + y),
                    )
                } else {
                    (cur, (x1, y1), (x2, y2), (x, y))
                };
                for s in 1..=segs {
                    let t = s as f32 / segs as f32;
                    let mt = 1.0 - t;
                    let px = mt * mt * mt * p0.0
                        + 3.0 * mt * mt * t * p1.0
                        + 3.0 * mt * t * t * p2.0
                        + t * t * t * p3.0;
                    let py = mt * mt * mt * p0.1
                        + 3.0 * mt * mt * t * p1.1
                        + 3.0 * mt * t * t * p2.1
                        + t * t * t * p3.1;
                    out.push(PathCmd::LineTo(px, py));
                }
                cur = p3;
            }
            b'Z' | b'z' => {
                out.push(PathCmd::Close);
                cur = start;
            }
            _ => break,
        }
    }
    out
}

/// Extracts all `<path .../>` elements from a minimal inline SVG snippet.
#[must_use]
pub fn parse_svg_paths(svg: &str, curve_segments: usize) -> Vec<SvgPathElement> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(idx) = rest.find("<path") {
        let after = &rest[idx + 5..];
        let Some(end) = after.find('>') else { break };
        let attrs = &after[..end];
        if let Some(d) = extract_attr(attrs, "d") {
            let stroke_width = extract_attr(attrs, "stroke-width")
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(1.0);
            out.push(SvgPathElement {
                commands: parse_svg_path_d(&d, curve_segments),
                fill: extract_attr(attrs, "fill").filter(|f| f != "none"),
                stroke: extract_attr(attrs, "stroke").filter(|s| s != "none"),
                stroke_width,
            });
        }
        rest = &after[end + 1..];
    }
    out
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    if let Some(i) = attrs.find(&needle) {
        let val = &attrs[i + needle.len()..];
        return val.find('"').map(|end| val[..end].to_string());
    }
    let sq = format!("{name}='");
    if let Some(i) = attrs.find(&sq) {
        let val = &attrs[i + sq.len()..];
        return val.find('\'').map(|end| val[..end].to_string());
    }
    None
}

enum Token {
    Cmd(u8),
    Num(f32),
}

fn next_num(tokens: &[Token], idx: &mut usize) -> Option<f32> {
    if let Some(Token::Num(v)) = tokens.get(*idx) {
        *idx += 1;
        Some(*v)
    } else {
        None
    }
}

fn tokenize(s: &str) -> Vec<Token> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
        } else if b.is_ascii_alphabetic() {
            out.push(Token::Cmd(b));
            i += 1;
        } else {
            let start = i;
            if bytes[i] == b'-' || bytes[i] == b'+' {
                i += 1;
            }
            let mut seen_dot = false;
            while i < bytes.len() {
                let c = bytes[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == b'.' && !seen_dot {
                    seen_dot = true;
                    i += 1;
                } else {
                    break;
                }
            }
            if i == start {
                i += 1;
                continue;
            }
            if let Ok(num) = s[start..i].parse::<f32>() {
                out.push(Token::Num(num));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector_path::tessellate_path_fill;
    use astra_render::ColorRgba;

    #[test]
    fn parses_svg_path_lines_beziers_and_inline_elements() {
        let cmds = parse_svg_path_d("M10 10 L50 10 Q70 30 50 50 C30 70 10 50 10 10 Z", 4);
        assert_eq!(cmds.first(), Some(&PathCmd::MoveTo(10.0, 10.0)));
        assert_eq!(cmds.last(), Some(&PathCmd::Close));
        assert_eq!(cmds.len(), 1 + 1 + 4 + 4 + 1);

        let tris = tessellate_path_fill(
            &cmds,
            (100.0, 100.0),
            ColorRgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
        );
        assert!(tris.len() >= 9);

        let svg = r##"<svg viewBox="0 0 24 24"><path d="M0 0 H10 V10 H0 Z" fill="#fff" stroke="none"/><path d="M2 2 l8 8" fill="none" stroke="#000" stroke-width="2.5"/></svg>"##;
        let elems = parse_svg_paths(svg, 8);
        assert_eq!(elems.len(), 2);
        assert_eq!(elems[0].fill.as_deref(), Some("#fff"));
        assert!(elems[0].stroke.is_none());
        assert_eq!(elems[1].stroke.as_deref(), Some("#000"));
        assert!((elems[1].stroke_width - 2.5).abs() < 1e-5);
    }
}
