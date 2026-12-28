use super::{
    fps_status_color, to_rgba, with_alpha, FrametimeHistory, TARGET_120_FPS_MS, TARGET_60_FPS_MS,
};
use crate::prelude::*;
use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
use astra_style_layout::{Color, ThemeTokens};

pub fn fps_hud_pill(
    theme: &ThemeTokens,
    fps: f32,
    p1_low_fps: f32,
    frametime_ms: f32,
) -> impl View {
    let status = fps_status_color(theme, fps);
    container(
        row![8.0;
            dot(7.0).background(status),
            txt!("{:.0} FPS", fps.max(0.0)).font_size(12.0).bold(),
            txt!("1% {:.0}", p1_low_fps.max(0.0)).font_size(10.0).muted(),
            txt!("{:.1}ms", frametime_ms.max(0.0)).font_size(10.0).muted(),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(10.0, 5.0)
    .rounded(theme.radius_pill())
    .background(with_alpha(theme.background, 0.84))
    .border(1.0, with_alpha(status, 0.45))
}

/// Real-time frametime sparkline graph rendered via `canvas_view` with 60 FPS (`16.6ms`)
/// and 120 FPS (`8.3ms`) target reference hairlines.
///
/// Captures `*history` by value so rendering performs zero steady-state heap allocations.
#[must_use]
pub fn frametime_sparkline<const N: usize>(
    id: impl Into<String>,
    width: f32,
    height: f32,
    history: &FrametimeHistory<N>,
    accent: impl Into<Color>,
) -> impl View {
    let snapshot = *history;
    let line_color = to_rgba(accent.into());
    let bg_color = ColorRgba {
        r: 0.05,
        g: 0.06,
        b: 0.08,
        a: 0.80,
    };
    let border_color = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 0.14,
    };
    let target_60_color = ColorRgba {
        r: 0.96,
        g: 0.62,
        b: 0.04,
        a: 0.48,
    };
    let target_120_color = ColorRgba {
        r: 0.06,
        g: 0.73,
        b: 0.51,
        a: 0.48,
    };

    canvas_view(id, width, height, move |rect: Rect, dl: &mut DisplayList| {
        paint_frametime_sparkline(
            rect,
            &snapshot,
            line_color,
            bg_color,
            border_color,
            target_60_color,
            target_120_color,
            dl,
        );
    })
}

#[allow(clippy::too_many_arguments)]
fn paint_frametime_sparkline<const N: usize>(
    rect: Rect,
    history: &FrametimeHistory<N>,
    line_color: ColorRgba,
    bg_color: ColorRgba,
    border_color: ColorRgba,
    target_60_color: ColorRgba,
    target_120_color: ColorRgba,
    dl: &mut DisplayList,
) {
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: 6.0,
        color: bg_color,
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: 6.0,
        width: 1.0,
        color: border_color,
    });

    let pad = 4.0;
    let plot_x = rect.x + pad;
    let plot_y = rect.y + pad;
    let plot_w = (rect.width - pad * 2.0).max(1.0);
    let plot_h = (rect.height - pad * 2.0).max(1.0);

    let mut peak_ms = 24.0_f32;
    for ms in history.iter_ordered() {
        if ms > peak_ms {
            peak_ms = ms;
        }
    }
    let y_max = peak_ms * 1.1;

    let y_for_ms = |ms: f32| -> f32 {
        let frac = (ms / y_max).clamp(0.0, 1.0);
        plot_y + plot_h * (1.0 - frac)
    };

    // 60 FPS (16.67ms) and 120 FPS (8.33ms) reference hairlines.
    for (target_ms, color) in [
        (TARGET_60_FPS_MS, target_60_color),
        (TARGET_120_FPS_MS, target_120_color),
    ] {
        let y = y_for_ms(target_ms).round();
        dl.push(DrawCommand::Hairline {
            x0: plot_x,
            y0: y,
            x1: plot_x + plot_w,
            y1: y,
            color,
        });
    }

    let count = history.len();
    if count == 0 {
        return;
    }
    if count == 1 {
        if let Some(ms) = history.latest_ms() {
            dl.push(DrawCommand::Circle {
                center: (plot_x + plot_w * 0.5, y_for_ms(ms)),
                radius: 2.0,
                fill: Some(line_color),
                stroke: None,
            });
        }
        return;
    }

    let step_x = plot_w / (count - 1) as f32;
    let mut prev: Option<(f32, f32)> = None;
    for (i, ms) in history.iter_ordered().enumerate() {
        let pt = (plot_x + i as f32 * step_x, y_for_ms(ms));
        if let Some(start) = prev {
            dl.push(DrawCommand::Line {
                start,
                end: pt,
                width: 1.5,
                color: line_color,
            });
        }
        prev = Some(pt);
    }
}

/// Sleek translucent top-corner gaming telemetry HUD strip displaying FPS, 1% low,
/// GPU frame time, p99 latency, and VRAM usage.
#[must_use]
pub fn gaming_telemetry_bar(
    theme: &ThemeTokens,
    fps: f32,
    p1_low: f32,
    gpu_ms: f32,
    lat_p99_ms: f32,
    vram_mb: f32,
) -> impl View {
    let status = fps_status_color(theme, fps);
    container(
        row![10.0;
            row![6.0;
                dot(7.0).background(status),
                txt!("{:.0}", fps.max(0.0)).font_size(13.0).bold(),
                txt!("FPS").font_size(10.0).muted(),
            ]
            .align_items(CrossAlign::Center),
            vertical_divider(),
            telemetry_metric("1%", format!("{:.0}", p1_low.max(0.0))),
            vertical_divider(),
            telemetry_metric("GPU", format!("{:.1}ms", gpu_ms.max(0.0))),
            vertical_divider(),
            telemetry_metric("P99", format!("{:.1}ms", lat_p99_ms.max(0.0))),
            vertical_divider(),
            telemetry_metric("VRAM", format!("{:.0}MB", vram_mb.max(0.0))),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 6.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.background, 0.80))
    .frosted_glass(10.0)
    .border(1.0, theme.border())
}

fn telemetry_metric(label: &str, value: String) -> impl View {
    row![4.0;
        txt!("{}", label).font_size(10.0).muted(),
        txt!("{}", value).font_size(11.0).semibold(),
    ]
    .align_items(CrossAlign::Center)
}

/// Crisp pixel-aligned center crosshair rendered via `canvas_view`.
///
/// `size` is the total bounding square in logical pixels, `gap` is the center gap radius
/// from the midpoint to each arm, and `thickness` is the stroke width of each arm.
#[must_use]
pub fn crosshair_overlay(
    id: impl Into<String>,
    size: f32,
    gap: f32,
    thickness: f32,
    color: impl Into<Color>,
) -> impl View {
    let size = size.max(4.0);
    let gap = gap.max(0.0);
    let thickness = thickness.max(1.0).round();
    let rgba = to_rgba(color.into());

    canvas_view(id, size, size, move |rect: Rect, dl: &mut DisplayList| {
        let cx = (rect.x + rect.width * 0.5).round();
        let cy = (rect.y + rect.height * 0.5).round();
        let half_t = (thickness * 0.5).floor();
        let arm_len = ((rect.width.min(rect.height) * 0.5) - gap).max(1.0).round();
        let gap_px = gap.round();

        // Top, bottom, left, right pixel-aligned arms.
        let arms = [
            Rect::new(cx - half_t, cy - gap_px - arm_len, thickness, arm_len),
            Rect::new(cx - half_t, cy + gap_px, thickness, arm_len),
            Rect::new(cx - gap_px - arm_len, cy - half_t, arm_len, thickness),
            Rect::new(cx + gap_px, cy - half_t, arm_len, thickness),
        ];
        for arm in arms {
            dl.push(DrawCommand::FillRect {
                rect: arm,
                color: rgba,
            });
        }
    })
}

/// Non-intrusive achievement or status toast banner with a semantic accent bar.
#[must_use]
pub fn hud_toast(
    theme: &ThemeTokens,
    title: &str,
    subtitle: &str,
    accent: impl Into<Color>,
) -> impl View {
    let accent = accent.into();
    container(
        row![10.0;
            container(spacer())
                .width(3.0)
                .height(28.0)
                .rounded(theme.radius_pill())
                .background(accent),
            col![2.0;
                txt!("{}", title).font_size(12.0).bold(),
                txt!("{}", subtitle).font_size(11.0).muted(),
            ],
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 9.0)
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.88))
    .frosted_glass(12.0)
    .border(1.0, with_alpha(accent, 0.45))
}

