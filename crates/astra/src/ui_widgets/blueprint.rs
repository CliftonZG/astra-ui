//! Token-efficient declarative UI Blueprint compiler for Astra UI.
//!
//! Lets developers and AI assistants author complete, themed, interactive Astra screens—
//! including live scientific plots, geodesic maps, and on-screen keyboards—using 60–80%
//! fewer tokens than verbose Rust builder chains.
//!
//! # Syntax (2-space indentation for nesting)
//! ```text
//! col 12
//!   title Physics Lab
//!   row 8
//!     kpi Velocity | 9.81 m/s | +0.2%
//!     btn Reset | reset_lab
//!   plot sin(x) | -6.28..6.28 | -1.5..1.5
//!   map 47.61,-122.33,Seattle -> 39.74,-104.99,Denver
//!   osk pin
//! ```

use crate::prelude::*;
use crate::ui_widgets::geo_map::{geo_map_view, MapRoute, MapViewport, MapWaypoint};
use crate::ui_widgets::osk::{KeyLayer, OskState};
use crate::ui_widgets::sci_plot::{function_plot_view, FunctionSeries, PlotBounds};
use crate::ui_widgets::soft_keyboard::soft_keyboard;
use astra_style_layout::ThemeTokens;
use astra_widgets::ViewNode;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_BP_ID: AtomicU64 = AtomicU64::new(1);

fn bp_id(prefix: &str) -> String {
    let n = NEXT_BP_ID.fetch_add(1, Ordering::Relaxed);
    format!("__bp_{prefix}_{n}")
}

#[derive(Debug)]
struct LineNode<'a> {
    indent: usize,
    text: &'a str,
    children: Vec<LineNode<'a>>,
}

fn parse_indented<'a>(src: &'a str) -> Vec<LineNode<'a>> {
    let mut flat: Vec<(usize, &'a str)> = src
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let indent = line.bytes().take_while(|&b| b == b' ').count();
            Some((indent, trimmed))
        })
        .collect();
    build_forest(&mut flat, 0)
}

fn build_forest<'a>(lines: &mut Vec<(usize, &'a str)>, min_indent: usize) -> Vec<LineNode<'a>> {
    let mut out = Vec::new();
    while let Some(&(indent, text)) = lines.first() {
        if indent < min_indent {
            break;
        }
        lines.remove(0);
        let child_min = lines
            .first()
            .map(|&(next_i, _)| next_i)
            .filter(|&next_i| next_i > indent);
        let children = match child_min {
            Some(ci) => build_forest(lines, ci),
            None => Vec::new(),
        };
        out.push(LineNode {
            indent,
            text,
            children,
        });
    }
    out
}

fn parse_range(raw: &str, fallback: (f64, f64)) -> (f64, f64) {
    raw.trim()
        .split_once("..")
        .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
        .unwrap_or(fallback)
}

fn parse_waypoint(raw: &str) -> Option<MapWaypoint> {
    let mut parts = raw.split(',').map(str::trim);
    let lat: f64 = parts.next()?.parse().ok()?;
    let lon: f64 = parts.next()?.parse().ok()?;
    let label = parts.next().unwrap_or("Point");
    Some(MapWaypoint::new(label, lat, lon))
}

fn compile_node(theme: &ThemeTokens, node: &LineNode<'_>, next_id: &mut u64) -> ViewNode {
    let (cmd, rest) = node
        .text
        .split_once(' ')
        .map(|(c, r)| (c.trim(), r.trim()))
        .unwrap_or((node.text.trim(), ""));

    match cmd {
        "col" => {
            let gap = rest.parse::<f32>().unwrap_or(8.0);
            let mut stack = vstack(gap);
            for child in &node.children {
                stack = stack.push(compile_node(theme, child, next_id));
            }
            stack.into_node(next_id)
        }
        "row" => {
            let gap = rest.parse::<f32>().unwrap_or(8.0);
            let mut stack = hstack(gap);
            for child in &node.children {
                stack = stack.push(compile_node(theme, child, next_id));
            }
            stack.into_node(next_id)
        }
        "card" => {
            let mut body = vstack(8.0);
            if !rest.is_empty() {
                body = body.push(text(rest).text_size(15.0).semibold());
            }
            for child in &node.children {
                body = body.push(compile_node(theme, child, next_id));
            }
            container(body).pad(12.0)
                .rounded(theme.radius_md())
                .background(theme.surface)
                .border(1.0, theme.border())
                .into_node(next_id)
        }
        "title" => text(rest).text_size(20.0).semibold().into_node(next_id),
        "text" => text(rest).into_node(next_id),
        "muted" => text(rest).muted().into_node(next_id),
        "divider" => divider().into_node(next_id),
        "btn" => {
            let (label, action) = rest
                .split_once('|')
                .map(|(l, a)| (l.trim(), a.trim()))
                .unwrap_or((rest, rest));
            button(label).on_click_id(action).into_node(next_id)
        }
        "input" => text_field(rest).size(260.0, 36.0).into_node(next_id),
        "kv" => {
            let (k, v) = rest
                .split_once('|')
                .map(|(a, b)| (a.trim(), b.trim()))
                .unwrap_or((rest, ""));
            hstack(8.0)
                .push(text(k).muted())
                .push(text(v).mono())
                .into_node(next_id)
        }
        "kpi" => {
            let mut parts = rest.split('|').map(str::trim);
            let label = parts.next().unwrap_or("");
            let value = parts.next().unwrap_or("");
            let delta = parts.next().unwrap_or("");
            vstack(2.0)
                .push(text(label).text_size(11.5).muted())
                .push(text(value).text_size(22.0).semibold().mono())
                .push(text(delta).text_size(11.5))
                .into_node(next_id)
        }
        "plot" => {
            let mut parts = rest.split('|').map(str::trim);
            let expr = parts.next().unwrap_or("sin(x)");
            let (x0, x1) = parse_range(parts.next().unwrap_or("-6.28..6.28"), (-std::f64::consts::TAU, std::f64::consts::TAU));
            let (y0, y1) = parse_range(parts.next().unwrap_or("-1.5..1.5"), (-1.5, 1.5));
            function_plot_view(
                theme,
                bp_id("plot"),
                360.0,
                190.0,
                PlotBounds::new(x0, x1, y0, y1),
                vec![FunctionSeries::new(expr, expr, theme.accent)],
            )
            .into_node(next_id)
        }
        "map" => {
            let mut waypoints = Vec::new();
            let mut routes = Vec::new();
            if let Some((a_raw, b_raw)) = rest.split_once("->") {
                if let (Some(a), Some(b)) = (parse_waypoint(a_raw), parse_waypoint(b_raw)) {
                    routes.push(MapRoute {
                        from: a.coord,
                        to: b.coord,
                        color: None,
                    });
                    waypoints.push(a);
                    waypoints.push(b);
                }
            } else if let Some(wp) = parse_waypoint(rest) {
                waypoints.push(wp);
            }
            let coords: Vec<_> = waypoints.iter().map(|w| w.coord).collect();
            let vp = MapViewport::fit(&coords);
            geo_map_view(theme, bp_id("map"), 360.0, 200.0, vp, waypoints, routes)
                .into_node(next_id)
        }
        "osk" => {
            let layer = match rest {
                "symbols" => KeyLayer::Symbols,
                "numbers" => KeyLayer::Numbers,
                "pin" => KeyLayer::Pin,
                _ => KeyLayer::Letters,
            };
            let state = OskState::new(layer);
            soft_keyboard(&state).into_node(next_id)
        }
        _ => {
            let _ = node.indent;
            text(node.text).into_node(next_id)
        }
    }
}

/// Compiles a compact indentation-based Blueprint string directly into a live Astra [`ViewNode`].
#[must_use]
pub fn compile_blueprint(theme: &ThemeTokens, spec: &str, next_id: &mut u64) -> ViewNode {
    let forest = parse_indented(spec);
    if forest.len() == 1 {
        compile_node(theme, &forest[0], next_id)
    } else {
        let mut root = vstack(8.0);
        for item in &forest {
            root = root.push(compile_node(theme, item, next_id));
        }
        root.into_node(next_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::DrawCommand;

    #[test]
    fn compiles_and_mounts_full_multidisciplinary_screen_from_10_lines() {
        clear_canvas_painters();
        let theme = ThemeTokens::dark();
        let spec = r#"
col 10
  title Field Science Console
  card Telemetry
    row 12
      kpi Altitude | 2,410 m | +18 m
      btn Sync | sync_now
  plot sin(x) * 0.8 | -6.28..6.28 | -1.2..1.2
  map 47.61,-122.33,Seattle -> 39.74,-104.99,Denver
  osk pin
"#;
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let mut next_id = 1;
        let root = compile_blueprint(&theme, spec, &mut next_id);
        app.mount_view_node(
            root,
            Constraints {
                max_width: 480.0,
                max_height: 900.0,
            },
        );
        assert!(app
            .hit_targets
            .targets()
            .iter()
            .any(|t| t.action.as_deref() == Some("sync_now")));
        assert!(app
            .hit_targets
            .targets()
            .iter()
            .any(|t| t.action.as_deref() == Some("osk:char:1") && t.preserve_focus));
        let path_strokes = app
            .last_display_list
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PathStroke { .. }))
            .count();
        assert!(path_strokes >= 2, "expected rendered plot + geodesic route");
        clear_canvas_painters();
    }
}
