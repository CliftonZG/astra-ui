//! Real GPU/software-rendered scientific & math plotting canvases for Astra UI.
//!
//! Renders through [`canvas_view`] and backend-agnostic [`DrawCommand`] primitives
//! (`PathStroke`, `RoundedRect`, `Hairline`, `AlignedTextRun`) so every plot works
//! identically on wgpu, Metal, and software renderers and adapts live to [`ThemeTokens`].

use crate::prelude::*;
use crate::ui_widgets::domain::stats::{histogram_bins, linear_regression, summarize};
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

/// Evaluates a mathematical formula of `x` supporting `+ - * / ^ ( )`, unary `-`,
/// constants `pi`/`e`, and functions `sin`, `cos`, `tan`, `exp`, `ln`, `log10`, `sqrt`, `abs`.
pub fn eval_formula_at(expr: &str, x_val: f64) -> Result<f64, String> {
    let mut p = FormulaParser {
        src: expr.as_bytes(),
        pos: 0,
        x_val,
    };
    let out = p.parse_add_sub()?;
    p.skip_ws();
    if p.pos < p.src.len() {
        return Err(format!("Unexpected token at byte {}", p.pos));
    }
    Ok(out)
}

struct FormulaParser<'a> {
    src: &'a [u8],
    pos: usize,
    x_val: f64,
}

impl FormulaParser<'_> {
    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn parse_add_sub(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_mul_div()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    lhs += self.parse_mul_div()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    lhs -= self.parse_mul_div()?;
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn parse_mul_div(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_pow()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    lhs *= self.parse_pow()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    lhs /= self.parse_pow()?;
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn parse_pow(&mut self) -> Result<f64, String> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            Ok(base.powf(self.parse_pow()?))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(b'-') => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        self.skip_ws();
        let Some(&ch) = self.src.get(self.pos) else {
            return Err("Unexpected end of formula".to_owned());
        };
        if ch == b'(' {
            self.pos += 1;
            let val = self.parse_add_sub()?;
            if self.peek() != Some(b')') {
                return Err("Missing ')'".to_owned());
            }
            self.pos += 1;
            return Ok(val);
        }
        if ch.is_ascii_alphabetic() {
            let start = self.pos;
            while self.pos < self.src.len() && self.src[self.pos].is_ascii_alphanumeric() {
                self.pos += 1;
            }
            let ident =
                std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| "Invalid UTF-8")?;
            return match ident {
                "x" => Ok(self.x_val),
                "pi" => Ok(std::f64::consts::PI),
                "e" => Ok(std::f64::consts::E),
                name => {
                    if self.peek() != Some(b'(') {
                        return Err(format!("Unknown symbol '{name}'"));
                    }
                    self.pos += 1;
                    let arg = self.parse_add_sub()?;
                    if self.peek() != Some(b')') {
                        return Err("Missing ')'".to_owned());
                    }
                    self.pos += 1;
                    match name {
                        "sin" => Ok(arg.sin()),
                        "cos" => Ok(arg.cos()),
                        "tan" => Ok(arg.tan()),
                        "exp" => Ok(arg.exp()),
                        "ln" => Ok(arg.ln()),
                        "log10" => Ok(arg.log10()),
                        "sqrt" => Ok(arg.sqrt()),
                        "abs" => Ok(arg.abs()),
                        _ => Err(format!("Unknown function '{name}'")),
                    }
                }
            };
        }
        let start = self.pos;
        while self.pos < self.src.len()
            && (self.src[self.pos].is_ascii_digit() || self.src[self.pos] == b'.')
        {
            self.pos += 1;
        }
        let raw = std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| "Invalid UTF-8")?;
        raw.parse::<f64>().map_err(|e| format!("Bad number: {e}"))
    }
}

/// Cartesian viewport bounds for scientific plotting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotBounds {
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

impl PlotBounds {
    #[must_use]
    pub fn new(x_min: f64, x_max: f64, y_min: f64, y_max: f64) -> Self {
        Self {
            x_min,
            x_max: if (x_max - x_min).abs() < 1e-9 {
                x_min + 1.0
            } else {
                x_max
            },
            y_min,
            y_max: if (y_max - y_min).abs() < 1e-9 {
                y_min + 1.0
            } else {
                y_max
            },
        }
    }

    fn map(&self, x: f64, y: f64, plot: Rect) -> (f32, f32) {
        let tx = ((x - self.x_min) / (self.x_max - self.x_min)) as f32;
        let ty = ((y - self.y_min) / (self.y_max - self.y_min)) as f32;
        (plot.x + tx * plot.width, plot.y + (1.0 - ty) * plot.height)
    }
}

/// Named mathematical curve series plotted inside [`function_plot_view`].
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionSeries {
    pub label: String,
    pub expr: String,
    pub color: Color,
    pub stroke_width: f32,
}

impl FunctionSeries {
    #[must_use]
    pub fn new(label: impl Into<String>, expr: impl Into<String>, color: Color) -> Self {
        Self {
            label: label.into(),
            expr: expr.into(),
            color,
            stroke_width: 2.2,
        }
    }
}

fn paint_grid_and_axes(
    plot: Rect,
    bounds: PlotBounds,
    fg: ColorRgba,
    dl: &mut DisplayList,
) {
    let grid = with_a(fg, 0.10);
    let axis = with_a(fg, 0.35);
    let tick_fg = with_a(fg, 0.70);
    let steps = 4usize;

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let gx = plot.x + t * plot.width;
        let gy = plot.y + (1.0 - t) * plot.height;
        dl.push(DrawCommand::Hairline {
            x0: gx,
            y0: plot.y,
            x1: gx,
            y1: plot.y + plot.height,
            color: grid,
        });
        dl.push(DrawCommand::Hairline {
            x0: plot.x,
            y0: gy,
            x1: plot.x + plot.width,
            y1: gy,
            color: grid,
        });

        let xv = bounds.x_min + (bounds.x_max - bounds.x_min) * f64::from(t);
        let yv = bounds.y_min + (bounds.y_max - bounds.y_min) * f64::from(t);
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(gx - 22.0, plot.y + plot.height + 3.0, 44.0, 14.0),
            text: format!("{xv:.1}"),
            font_size: 9.5,
            style: TextWeightStyle::Mono,
            align: TextAlign::Center,
            color: tick_fg,
        });
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(plot.x - 42.0, gy - 7.0, 38.0, 14.0),
            text: format!("{yv:.1}"),
            font_size: 9.5,
            style: TextWeightStyle::Mono,
            align: TextAlign::End,
            color: tick_fg,
        });
    }

    if bounds.x_min <= 0.0 && bounds.x_max >= 0.0 {
        let (zx, _) = bounds.map(0.0, 0.0, plot);
        dl.push(DrawCommand::Hairline {
            x0: zx,
            y0: plot.y,
            x1: zx,
            y1: plot.y + plot.height,
            color: axis,
        });
    }
    if bounds.y_min <= 0.0 && bounds.y_max >= 0.0 {
        let (_, zy) = bounds.map(0.0, 0.0, plot);
        dl.push(DrawCommand::Hairline {
            x0: plot.x,
            y0: zy,
            x1: plot.x + plot.width,
            y1: zy,
            color: axis,
        });
    }
}

/// Renders a multi-series live mathematical function plot with Cartesian axes, discontinuity
/// handling, and a theme-aware legend.
pub fn function_plot_view(
    theme: &ThemeTokens,
    id: impl Into<String>,
    width: f32,
    height: f32,
    bounds: PlotBounds,
    series: Vec<FunctionSeries>,
) -> impl View {
    let bg = to_rgba(theme.surface);
    let fg = to_rgba(theme.foreground);
    let radius = theme.radius_md();

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius,
            color: bg,
        });
        let plot = Rect::new(
            rect.x + 46.0,
            rect.y + 24.0,
            (rect.width - 62.0).max(16.0),
            (rect.height - 46.0).max(16.0),
        );
        paint_grid_and_axes(plot, bounds, fg, dl);

        let samples = (plot.width as usize).clamp(48, 240);
        let y_span = (bounds.y_max - bounds.y_min).abs().max(1e-6);

        for (s_idx, s) in series.iter().enumerate() {
            let mut path = VectorPath::new();
            let mut prev_y: Option<f64> = None;
            let mut pen_down = false;

            for i in 0..=samples {
                let t = i as f64 / samples as f64;
                let x = bounds.x_min + (bounds.x_max - bounds.x_min) * t;
                match eval_formula_at(&s.expr, x) {
                    Ok(y) if y.is_finite() => {
                        let jump = prev_y.is_some_and(|py| (y - py).abs() > y_span * 1.5);
                        let (px, py) = bounds.map(x, y, plot);
                        if !pen_down || jump {
                            path.move_to(px, py);
                            pen_down = true;
                        } else {
                            path.line_to(px, py);
                        }
                        prev_y = Some(y);
                    }
                    _ => {
                        pen_down = false;
                        prev_y = None;
                    }
                }
            }

            if !path.commands.is_empty() {
                dl.push(DrawCommand::PathStroke {
                    path,
                    width: s.stroke_width,
                    cap: StrokeCap::Round,
                    join: StrokeJoin::Round,
                    color: to_rgba(s.color),
                });
            }

            let lx = plot.x + s_idx as f32 * 110.0;
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(lx, rect.y + 8.0, 10.0, 10.0),
                radius: 3.0,
                color: to_rgba(s.color),
            });
            dl.push(DrawCommand::AlignedTextRun {
                rect: Rect::new(lx + 14.0, rect.y + 6.0, 94.0, 14.0),
                text: s.label.clone(),
                font_size: 10.0,
                style: TextWeightStyle::Sans,
                align: TextAlign::Start,
                color: with_a(fg, 0.88),
            });
        }
    })
}

/// Experimental data point with optional vertical error bar (`± err_y`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataPoint {
    pub x: f64,
    pub y: f64,
    pub err_y: f64,
}

/// Renders an experimental scatter plot with error bars, OLS linear regression fit, and `R²` readout.
pub fn scatter_regression_view(
    theme: &ThemeTokens,
    id: impl Into<String>,
    width: f32,
    height: f32,
    title: impl Into<String>,
    points: Vec<DataPoint>,
) -> impl View {
    let title = title.into();
    let bg = to_rgba(theme.surface);
    let fg = to_rgba(theme.foreground);
    let accent = to_rgba(theme.accent);
    let fit_color = to_rgba(theme.warning());
    let radius = theme.radius_md();

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius,
            color: bg,
        });
        let plot = Rect::new(
            rect.x + 46.0,
            rect.y + 26.0,
            (rect.width - 62.0).max(16.0),
            (rect.height - 48.0).max(16.0),
        );
        if points.is_empty() {
            return;
        }
        let mut x_min = f64::INFINITY;
        let mut x_max = f64::NEG_INFINITY;
        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        for p in &points {
            x_min = x_min.min(p.x);
            x_max = x_max.max(p.x);
            y_min = y_min.min(p.y - p.err_y.abs());
            y_max = y_max.max(p.y + p.err_y.abs());
        }
        let x_pad = ((x_max - x_min) * 0.1).max(0.5);
        let y_pad = ((y_max - y_min) * 0.12).max(0.5);
        let bounds = PlotBounds::new(x_min - x_pad, x_max + x_pad, y_min - y_pad, y_max + y_pad);
        paint_grid_and_axes(plot, bounds, fg, dl);

        let xs: Vec<f64> = points.iter().map(|p| p.x).collect();
        let ys: Vec<f64> = points.iter().map(|p| p.y).collect();
        let mut header = title.clone();

        if let Some((slope, intercept, r2)) = linear_regression(&xs, &ys) {
            let (x0, y0) = bounds.map(bounds.x_min, slope * bounds.x_min + intercept, plot);
            let (x1, y1) = bounds.map(bounds.x_max, slope * bounds.x_max + intercept, plot);
            let mut fit = VectorPath::new();
            fit.move_to(x0, y0).line_to(x1, y1);
            dl.push(DrawCommand::PathStroke {
                path: fit,
                width: 2.0,
                cap: StrokeCap::Round,
                join: StrokeJoin::Round,
                color: fit_color,
            });
            header = format!("{title}   y = {slope:.2}x + {intercept:.2}   R² = {r2:.3}");
        }

        for p in &points {
            let (px, py) = bounds.map(p.x, p.y, plot);
            if p.err_y.abs() > 0.0 {
                let (_, top_y) = bounds.map(p.x, p.y + p.err_y.abs(), plot);
                let (_, bot_y) = bounds.map(p.x, p.y - p.err_y.abs(), plot);
                dl.push(DrawCommand::Hairline {
                    x0: px,
                    y0: top_y,
                    x1: px,
                    y1: bot_y,
                    color: with_a(accent, 0.7),
                });
            }
            dl.push(DrawCommand::RoundedRect {
                rect: Rect::new(px - 3.5, py - 3.5, 7.0, 7.0),
                radius: 3.5,
                color: accent,
            });
        }

        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(plot.x, rect.y + 6.0, plot.width, 16.0),
            text: header,
            font_size: 10.5,
            style: TextWeightStyle::Mono,
            align: TextAlign::Start,
            color: with_a(fg, 0.9),
        });
    })
}

/// Renders a live distribution histogram with mean/median markers and summary statistics.
pub fn histogram_plot_view(
    theme: &ThemeTokens,
    id: impl Into<String>,
    width: f32,
    height: f32,
    title: impl Into<String>,
    samples: Vec<f64>,
    bins: usize,
) -> impl View {
    let title = title.into();
    let bg = to_rgba(theme.surface);
    let fg = to_rgba(theme.foreground);
    let accent = to_rgba(theme.accent);
    let mean_col = to_rgba(theme.success());
    let radius = theme.radius_md();

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        dl.push(DrawCommand::RoundedRect {
            rect,
            radius,
            color: bg,
        });
        let Some(stats) = summarize(&samples) else {
            return;
        };
        let counts = histogram_bins(&samples, bins.max(2));
        let max_count = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
        let plot = Rect::new(
            rect.x + 16.0,
            rect.y + 28.0,
            (rect.width - 32.0).max(16.0),
            (rect.height - 44.0).max(16.0),
        );
        let slot_w = plot.width / counts.len() as f32;
        for (i, &c) in counts.iter().enumerate() {
            let h = (c as f32 / max_count) * plot.height;
            if h > 0.0 {
                dl.push(DrawCommand::RoundedRect {
                    rect: Rect::new(
                        plot.x + i as f32 * slot_w + 1.5,
                        plot.y + plot.height - h,
                        (slot_w - 3.0).max(2.0),
                        h,
                    ),
                    radius: 2.5,
                    color: with_a(accent, 0.85),
                });
            }
        }
        let span = (stats.max - stats.min).max(1e-9);
        let mean_x = plot.x + ((stats.mean - stats.min) / span) as f32 * plot.width;
        dl.push(DrawCommand::Hairline {
            x0: mean_x,
            y0: plot.y,
            x1: mean_x,
            y1: plot.y + plot.height,
            color: mean_col,
        });
        dl.push(DrawCommand::AlignedTextRun {
            rect: Rect::new(plot.x, rect.y + 7.0, plot.width, 16.0),
            text: format!(
                "{title}   n={}  μ={:.2}  σ={:.2}  med={:.2}",
                stats.count, stats.mean, stats.std_dev, stats.median
            ),
            font_size: 10.5,
            style: TextWeightStyle::Mono,
            align: TextAlign::Start,
            color: with_a(fg, 0.9),
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_and_scatter_plots_emit_real_display_list_geometry() {
        clear_canvas_painters();
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        let mut next_id = 1;
        let view = vstack(8.0)
            .push(function_plot_view(
                &theme,
                "fn_plot",
                320.0,
                180.0,
                PlotBounds::new(-6.0, 6.0, -1.5, 1.5),
                vec![FunctionSeries::new("sin(x)", "sin(x)", theme.accent)],
            ))
            .push(scatter_regression_view(
                &theme,
                "reg_plot",
                320.0,
                180.0,
                "Lab Fit",
                vec![
                    DataPoint { x: 1.0, y: 2.1, err_y: 0.2 },
                    DataPoint { x: 2.0, y: 4.0, err_y: 0.2 },
                    DataPoint { x: 3.0, y: 6.1, err_y: 0.2 },
                ],
            ));
        app.mount_view_node(
            view.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 440.0,
            },
        );
        let strokes = app
            .last_display_list
            .commands
            .iter()
            .filter(|c| matches!(c, DrawCommand::PathStroke { .. }))
            .count();
        assert!(strokes >= 2, "expected curve + regression line PathStroke commands");
        clear_canvas_painters();
    }
}
