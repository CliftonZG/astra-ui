//! Real GPU/software-rendered geographic map & geodesic route canvas for Astra UI.
//!
//! Renders a lat/lon graticule, DMS border labels, spherically interpolated great-circle
//! routes with distance/bearing callouts, waypoint pins, and a scale bar using backend-agnostic
//! [`DrawCommand`] primitives—no external map tile server required.

use crate::prelude::*;
use crate::ui_widgets::domain::geo::{format_dms, LatLon};
use astra_render::{
    ColorRgba, DisplayList, DrawCommand, Rect, StrokeCap, StrokeJoin, TextAlign, TextWeightStyle,
    VectorPath,
};
use astra_style_layout::{Color, ThemeTokens};

const fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

const fn with_a(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba { a, ..c }
}

/// Geographic bounding box for [`geo_map_view`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapViewport {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl MapViewport {
    #[must_use]
    pub fn new(min_lat: f64, max_lat: f64, min_lon: f64, max_lon: f64) -> Self {
        let min_lat = min_lat.clamp(-85.0, 85.0);
        let max_lat = max_lat.clamp(min_lat + 0.01, 85.0);
        let min_lon = min_lon.clamp(-180.0, 180.0);
        let max_lon = max_lon.clamp(min_lon + 0.01, 180.0);
        Self {
            min_lat,
            max_lat,
            min_lon,
            max_lon,
        }
    }

    /// Fits a viewport comfortably around a set of waypoints with padding.
    #[must_use]
    pub fn fit(points: &[LatLon]) -> Self {
        if points.is_empty() {
            return Self::new(-60.0, 75.0, -170.0, 170.0);
        }
        let mut min_lat = 85.0f64;
        let mut max_lat = -85.0f64;
        let mut min_lon = 180.0f64;
        let mut max_lon = -180.0f64;
        for p in points {
            min_lat = min_lat.min(p.lat);
            max_lat = max_lat.max(p.lat);
            min_lon = min_lon.min(p.lon);
            max_lon = max_lon.max(p.lon);
        }
        let pad_lat = ((max_lat - min_lat) * 0.2).max(2.0);
        let pad_lon = ((max_lon - min_lon) * 0.2).max(2.0);
        Self::new(
            min_lat - pad_lat,
            max_lat + pad_lat,
            min_lon - pad_lon,
            max_lon + pad_lon,
        )
    }

    /// Projects a [`LatLon`] coordinate into pixel coordinates inside `rect`.
    #[must_use]
    pub fn project(&self, coord: LatLon, rect: Rect) -> (f32, f32) {
        let tx = ((coord.lon - self.min_lon) / (self.max_lon - self.min_lon)) as f32;
        let ty = ((coord.lat - self.min_lat) / (self.max_lat - self.min_lat)) as f32;
        (rect.x + tx * rect.width, rect.y + (1.0 - ty) * rect.height)
    }

    /// Unprojects a pixel coordinate inside `rect` back into a [`LatLon`].
    #[must_use]
    pub fn unproject(&self, px: f32, py: f32, rect: Rect) -> LatLon {
        let tx = f64::from(((px - rect.x) / rect.width.max(1.0)).clamp(0.0, 1.0));
        let ty = f64::from((1.0 - (py - rect.y) / rect.height.max(1.0)).clamp(0.0, 1.0));
        LatLon::new(
            self.min_lat + (self.max_lat - self.min_lat) * ty,
            self.min_lon + (self.max_lon - self.min_lon) * tx,
        )
    }
}

/// Named pin displayed on [`geo_map_view`].
#[derive(Debug, Clone, PartialEq)]
pub struct MapWaypoint {
    pub label: String,
    pub coord: LatLon,
    pub color: Option<Color>,
}

impl MapWaypoint {
    #[must_use]
    pub fn new(label: impl Into<String>, lat: f64, lon: f64) -> Self {
        Self {
            label: label.into(),
            coord: LatLon::new(lat, lon),
            color: None,
        }
    }
}

/// Great-circle route segment between two geographic coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct MapRoute {
    pub from: LatLon,
    pub to: LatLon,
    pub color: Option<Color>,
}

/// Spherically interpolates `steps + 1` points along the great circle from `a` to `b`.
#[must_use]
pub fn sample_geodesic(a: LatLon, b: LatLon, steps: usize) -> Vec<LatLon> {
    let n = steps.max(2);
    let to_vec = |p: LatLon| {
        let lat = p.lat.to_radians();
        let lon = p.lon.to_radians();
        [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
    };
    let va = to_vec(a);
    let vb = to_vec(b);
    let dot = (va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    let sin_omega = omega.sin();

    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let (wa, wb) = if sin_omega.abs() < 1e-6 {
                (1.0 - t, t)
            } else {
                (((1.0 - t) * omega).sin() / sin_omega, (t * omega).sin() / sin_omega)
            };
            let x = wa * va[0] + wb * vb[0];
            let y = wa * va[1] + wb * vb[1];
            let z = wa * va[2] + wb * vb[2];
            let lat = z.atan2((x * x + y * y).sqrt()).to_degrees();
            let lon = y.atan2(x).to_degrees();
            LatLon::new(lat, lon)
        })
        .collect()
}

/// Renders an interactive-ready geographic graticule, geodesic routes, waypoint pins,
/// distance/bearing annotations, and a dynamic kilometer scale bar.
pub fn geo_map_view(
    theme: &ThemeTokens,
    id: impl Into<String>,
    width: f32,
    height: f32,
    viewport: MapViewport,
    waypoints: Vec<MapWaypoint>,
    routes: Vec<MapRoute>,
) -> impl View {
    let bg = to_rgba(theme.surface);
    let fg = to_rgba(theme.foreground);
    let accent = to_rgba(theme.accent);
    let route_default = to_rgba(theme.success());
    let radius = theme.radius_md();

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius,
            color: bg,
        });
        let map = Rect::new(
            rect.x + 54.0,
            rect.y + 18.0,
            (rect.width - 70.0).max(24.0),
            (rect.height - 44.0).max(24.0),
        );

        let grid = with_a(fg, 0.12);
        let label_fg = with_a(fg, 0.72);
        let steps = 4usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let gx = map.x + t * map.width;
            let gy = map.y + (1.0 - t) * map.height;
            dl.push(DrawCommand::Hairline {
                x0: gx,
                y0: map.y,
                x1: gx,
                y1: map.y + map.height,
                color: grid,
            });
            dl.push(DrawCommand::Hairline {
                x0: map.x,
                y0: gy,
                x1: map.x + map.width,
                y1: gy,
                color: grid,
            });
            let lon = viewport.min_lon + (viewport.max_lon - viewport.min_lon) * f64::from(t);
            let lat = viewport.min_lat + (viewport.max_lat - viewport.min_lat) * f64::from(t);
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(gx - 34.0, map.y + map.height + 4.0, 68.0, 14.0),
                text: format_dms(lon, false),
                font_size: 8.5,
                style: TextWeightStyle::Mono,
                align: TextAlign::Center,
                color: label_fg,
            });
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(rect.x + 2.0, gy - 7.0, 50.0, 14.0),
                text: format_dms(lat, true),
                font_size: 8.5,
                style: TextWeightStyle::Mono,
                align: TextAlign::End,
                color: label_fg,
            });
        }

        for r in &routes {
            let arc = sample_geodesic(r.from, r.to, 32);
            let mut path = VectorPath::new();
            for (idx, &pt) in arc.iter().enumerate() {
                let (px, py) = viewport.project(pt, map);
                if idx == 0 {
                    path.move_to(px, py);
                } else {
                    path.line_to(px, py);
                }
            }
            dl.push(DrawCommand::PathStroke {
                path,
                width: 2.2,
                cap: StrokeCap::Round,
                join: StrokeJoin::Round,
                color: r.color.map(to_rgba).unwrap_or(route_default),
            });
            let mid = arc[arc.len() / 2];
            let (mx, my) = viewport.project(mid, map);
            let km = r.from.distance_km(r.to);
            let brg = r.from.initial_bearing_deg(r.to);
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(mx - 58.0, my - 16.0, 116.0, 14.0),
                text: format!("{km:.0} km · {brg:.0}°"),
                font_size: 9.5,
                style: TextWeightStyle::Mono,
                align: TextAlign::Center,
                color: with_a(fg, 0.92),
            });
        }

        for wp in &waypoints {
            let (px, py) = viewport.project(wp.coord, map);
            let pin_col = wp.color.map(to_rgba).unwrap_or(accent);
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(px - 4.5, py - 4.5, 9.0, 9.0),
                radius: 4.5,
                color: pin_col,
            });
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(px + 7.0, py - 7.0, 96.0, 14.0),
                text: wp.label.clone(),
                font_size: 10.0,
                style: TextWeightStyle::Sans,
                align: TextAlign::Start,
                color: with_a(fg, 0.95),
            });
        }

        // Dynamic scale bar representing 25% of map width at viewport center latitude.
        let mid_lat = (viewport.min_lat + viewport.max_lat) * 0.5;
        let span_km = LatLon::new(mid_lat, viewport.min_lon)
            .distance_km(LatLon::new(mid_lat, viewport.max_lon));
        let bar_w = (map.width * 0.25).max(32.0);
        let bar_km = span_km * 0.25;
        let bx = map.x + map.width - bar_w - 8.0;
        let by = map.y + map.height - 10.0;
        dl.push(DrawCommand::Hairline {
            x0: bx,
            y0: by,
            x1: bx + bar_w,
            y1: by,
            color: with_a(fg, 0.85),
        });
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(bx, by - 14.0, bar_w, 12.0),
            text: format!("{bar_km:.0} km"),
            font_size: 9.0,
            style: TextWeightStyle::Mono,
            align: TextAlign::Center,
            color: with_a(fg, 0.85),
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_geodesic_route_and_roundtrips_projection() {
        clear_canvas_painters();
        let theme = ThemeTokens::dark();
        let seattle = MapWaypoint::new("Seattle", 47.6062, -122.3321);
        let denver = MapWaypoint::new("Denver", 39.7392, -104.9903);
        let vp = MapViewport::fit(&[seattle.coord, denver.coord]);
        let r = Rect::new(0.0, 0.0, 300.0, 200.0);
        let (px, py) = vp.project(seattle.coord, r);
        let back = vp.unproject(px, py, r);
        assert!((back.lat - seattle.coord.lat).abs() < 0.05);
        assert!((back.lon - seattle.coord.lon).abs() < 0.05);

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let mut next_id = 1;
        let view = geo_map_view(
            &theme,
            "route_map",
            360.0,
            220.0,
            vp,
            vec![seattle.clone(), denver.clone()],
            vec![MapRoute {
                from: seattle.coord,
                to: denver.coord,
                color: None,
            }],
        );
        app.mount_view_node(
            view.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 300.0,
            },
        );
        assert!(app
            .last_display_list
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::PathStroke { .. })));
        clear_canvas_painters();
    }
}
