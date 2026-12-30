use super::*;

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
