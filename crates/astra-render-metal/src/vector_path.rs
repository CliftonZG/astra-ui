//! Vector path command builder and triangle tessellator for custom shapes and SVG paths.

use crate::pipelines::quad::MetalQuadVertex;
use astra_render::ColorRgba;

/// 2D path command matching a minimal SVG / vector drawing subset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    Close,
}

/// Tessellates a closed polygon path into NDC triangles via fan triangulation.
///
/// Ideal for convex shapes, arrows, chevrons, badges, and imported SVG polylines.
#[must_use]
pub fn tessellate_path_fill(
    cmds: &[PathCmd],
    viewport: (f32, f32),
    color: ColorRgba,
) -> Vec<MetalQuadVertex> {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let to_ndc = |x: f32, y: f32| [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0];
    let rgba = [color.r, color.g, color.b, color.a];
    let mk = |pt: (f32, f32)| MetalQuadVertex {
        pos: to_ndc(pt.0, pt.1),
        local_uv: [0.5, 0.5],
        color: rgba,
        half_size: [1000.0, 1000.0],
        radius: 0.0,
        border_width: 0.0,
    };

    let mut verts = Vec::new();
    let mut contour: Vec<(f32, f32)> = Vec::new();

    let flush = |contour: &mut Vec<(f32, f32)>, out: &mut Vec<MetalQuadVertex>| {
        if contour.len() >= 3 {
            let p0 = contour[0];
            for pair in contour[1..].windows(2) {
                out.push(mk(p0));
                out.push(mk(pair[0]));
                out.push(mk(pair[1]));
            }
        }
        contour.clear();
    };

    for &cmd in cmds {
        match cmd {
            PathCmd::MoveTo(x, y) => {
                flush(&mut contour, &mut verts);
                contour.push((x, y));
            }
            PathCmd::LineTo(x, y) => contour.push((x, y)),
            PathCmd::Close => flush(&mut contour, &mut verts),
        }
    }
    flush(&mut contour, &mut verts);
    verts
}

/// Tessellates polyline stroke segments into screen-aligned quads of thickness `width`.
#[must_use]
pub fn tessellate_path_stroke(
    cmds: &[PathCmd],
    width: f32,
    viewport: (f32, f32),
    color: ColorRgba,
) -> Vec<MetalQuadVertex> {
    let vw = viewport.0.max(1.0);
    let vh = viewport.1.max(1.0);
    let to_ndc = |x: f32, y: f32| [(x / vw) * 2.0 - 1.0, 1.0 - (y / vh) * 2.0];
    let half_w = (width * 0.5).max(0.5);
    let rgba = [color.r, color.g, color.b, color.a];
    let mk = |x: f32, y: f32| MetalQuadVertex {
        pos: to_ndc(x, y),
        local_uv: [0.5, 0.5],
        color: rgba,
        half_size: [1000.0, 1000.0],
        radius: 0.0,
        border_width: 0.0,
    };

    let mut out = Vec::new();
    let mut start: Option<(f32, f32)> = None;
    let mut cur: Option<(f32, f32)> = None;

    let mut emit = |a: (f32, f32), b: (f32, f32)| {
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-4 {
            return;
        }
        let nx = (-dy / len) * half_w;
        let ny = (dx / len) * half_w;
        let p0 = mk(a.0 + nx, a.1 + ny);
        let p1 = mk(a.0 - nx, a.1 - ny);
        let p2 = mk(b.0 + nx, b.1 + ny);
        let p3 = mk(b.0 - nx, b.1 - ny);
        out.extend_from_slice(&[p0, p2, p1, p2, p3, p1]);
    };

    for &cmd in cmds {
        match cmd {
            PathCmd::MoveTo(x, y) => {
                start = Some((x, y));
                cur = Some((x, y));
            }
            PathCmd::LineTo(x, y) => {
                if let Some(prev) = cur {
                    emit(prev, (x, y));
                }
                cur = Some((x, y));
            }
            PathCmd::Close => {
                if let (Some(a), Some(b)) = (cur, start) {
                    emit(a, b);
                    cur = Some(b);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_path_fill_and_stroke_tessellate_cleanly() {
        let tri = [
            PathCmd::MoveTo(10.0, 10.0),
            PathCmd::LineTo(90.0, 10.0),
            PathCmd::LineTo(50.0, 80.0),
            PathCmd::Close,
        ];
        let c = ColorRgba {
            r: 0.2,
            g: 0.8,
            b: 0.4,
            a: 1.0,
        };
        assert_eq!(tessellate_path_fill(&tri, (200.0, 200.0), c).len(), 3);
        assert_eq!(
            tessellate_path_stroke(&tri, 2.0, (200.0, 200.0), c).len(),
            18
        );
    }
}
