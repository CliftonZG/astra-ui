//! GPU canvas renderers for Video NLE: multi-track magnetic timeline,
//! 3-way DaVinci color wheels, and RGB Parade waveform scope.

use super::model::{ColorGrade, NleTimeline, Timecode, TrackKind, TransitionKind};
use super::ops::compute_rgb_parade;
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Left track-header gutter width in pixels.
pub const TRACK_HEADER_WIDTH: f32 = 118.0;
/// Top timecode ruler height in pixels.
pub const RULER_HEIGHT: f32 = 26.0;

/// Result of clicking/dragging on the NLE timeline canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineHit {
    pub frame: i64,
    pub track_idx: Option<usize>,
    pub clip_id: Option<u64>,
}

/// Paints the multi-track NLE timeline (ruler, filmstrip clips, audio waveforms, playhead).
pub fn paint_nle_timeline(ctx: &mut DrawCtx<'_>, tl: &NleTimeline, theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.07, 0.08, 0.11, 1.0), 10.0);

    // Ruler & track header gutter backgrounds.
    ctx.rounded_rect(0.0, 0.0, w, RULER_HEIGHT, 0.0, Color::rgba(0.12, 0.13, 0.17, 1.0));
    ctx.rounded_rect(0.0, 0.0, TRACK_HEADER_WIDTH, h, 0.0, Color::rgba(0.11, 0.12, 0.16, 1.0));

    let z = tl.zoom_px_per_frame.max(0.25);
    let step_frames = ((60.0 / z).ceil() as i64).max(10);
    let first_tick = (tl.scroll_frame / step_frames) * step_frames;
    let mut f = first_tick;
    while (f - tl.scroll_frame) as f32 * z + TRACK_HEADER_WIDTH < w {
        let tx = TRACK_HEADER_WIDTH + (f - tl.scroll_frame) as f32 * z;
        if tx >= TRACK_HEADER_WIDTH {
            ctx.line(tx, RULER_HEIGHT - 8.0, tx, RULER_HEIGHT, 1.0, Color::rgba(0.45, 0.50, 0.60, 0.8));
            ctx.text(
                tx + 3.0,
                4.0,
                74.0,
                16.0,
                Timecode::new(f, tl.fps).format_smpte(),
                10.0,
                Color::rgba(0.68, 0.72, 0.80, 1.0),
            );
        }
        f += step_frames;
    }

    // In / Out range bracket.
    if let (Some(in_f), Some(out_f)) = (tl.in_marker, tl.out_marker) {
        let x0 = (TRACK_HEADER_WIDTH + (in_f - tl.scroll_frame) as f32 * z).max(TRACK_HEADER_WIDTH);
        let x1 = (TRACK_HEADER_WIDTH + (out_f - tl.scroll_frame) as f32 * z).min(w);
        if x1 > x0 {
            ctx.rounded_rect(x0, RULER_HEIGHT - 5.0, x1 - x0, 5.0, 2.0, Color::rgba(0.98, 0.74, 0.24, 0.9));
        }
    }

    // Paint tracks & clips.
    let mut y = RULER_HEIGHT + 4.0;
    for track in &tl.tracks {
        let th = track.height_px;
        ctx.rounded_rect(4.0, y, TRACK_HEADER_WIDTH - 8.0, th - 4.0, 6.0, Color::rgba(0.15, 0.17, 0.22, 1.0));
        let badge = match track.kind {
            TrackKind::Video => "V",
            TrackKind::Audio => "A",
            TrackKind::Title => "T",
            TrackKind::Adjustment => "FX",
        };
        ctx.text(12.0, y + 8.0, 24.0, 18.0, badge, 11.0, theme.accent);
        ctx.text(34.0, y + 8.0, TRACK_HEADER_WIDTH - 40.0, 18.0, &track.name, 11.5, theme.foreground);
        ctx.line(TRACK_HEADER_WIDTH, y + th - 2.0, w, y + th - 2.0, 1.0, Color::rgba(0.20, 0.22, 0.28, 0.7));

        for clip in &track.clips {
            let cx = TRACK_HEADER_WIDTH + (clip.start_frame - tl.scroll_frame) as f32 * z;
            let cw = (clip.duration_frames as f32 * z).max(6.0);
            if cx + cw < TRACK_HEADER_WIDTH || cx > w {
                continue;
            }
            let draw_x = cx.max(TRACK_HEADER_WIDTH);
            let draw_w = (cx + cw).min(w) - draw_x;
            let selected = tl.selected_clip == Some(clip.id);

            ctx.rounded_rect(draw_x, y + 2.0, draw_w, th - 8.0, 6.0, clip.color);

            // Audio waveform bars or video filmstrip dividers.
            if track.kind == TrackKind::Audio && !clip.waveform_peaks.is_empty() {
                let n = clip.waveform_peaks.len();
                let bar_w = (draw_w / n as f32).max(1.5);
                let mid_y = y + (th - 6.0) * 0.5;
                for (i, &pk) in clip.waveform_peaks.iter().enumerate() {
                    let bx = draw_x + i as f32 * bar_w;
                    if bx + 1.0 >= draw_x + draw_w {
                        break;
                    }
                    let amp = pk.clamp(0.05, 1.0) * (th * 0.34);
                    ctx.line(bx, mid_y - amp, bx, mid_y + amp, 1.5, Color::rgba(0.88, 0.96, 1.0, 0.75));
                }
            } else if track.kind == TrackKind::Video {
                let mut fx = draw_x + 36.0;
                while fx < draw_x + draw_w - 8.0 {
                    ctx.line(fx, y + 4.0, fx, y + th - 8.0, 1.0, Color::rgba(0.0, 0.0, 0.0, 0.22));
                    fx += 36.0;
                }
            }

            if clip.transition_in != TransitionKind::None && draw_w > 18.0 {
                ctx.line(draw_x, y + th - 8.0, draw_x + 14.0, y + 3.0, 1.5, Color::rgba(1.0, 1.0, 1.0, 0.75));
            }

            ctx.text(draw_x + 6.0, y + 6.0, (draw_w - 10.0).max(0.0), 16.0, &clip.title, 11.0, Color::WHITE);

            if selected {
                let hi = Color::rgba(1.0, 0.92, 0.42, 0.95);
                ctx.line(draw_x, y + 2.0, draw_x + draw_w, y + 2.0, 2.0, hi);
                ctx.line(draw_x, y + th - 6.0, draw_x + draw_w, y + th - 6.0, 2.0, hi);
            }
        }
        y += th;
    }

    // Red playhead line + top scrub handle.
    let px = TRACK_HEADER_WIDTH + (tl.playhead_frame - tl.scroll_frame) as f32 * z;
    if px >= TRACK_HEADER_WIDTH && px <= w {
        let red = Color::rgba(0.96, 0.28, 0.30, 1.0);
        ctx.rounded_rect(px - 6.0, 2.0, 12.0, 12.0, 3.0, red);
        ctx.line(px, 14.0, px, h, 2.0, red);
    }
}

/// Hit-tests a pointer coordinate `(x, y)` on the NLE timeline canvas.
#[must_use]
pub fn hit_test_nle_timeline(tl: &NleTimeline, x: f32, y: f32, _rect: Rect) -> Option<TimelineHit> {
    if x < TRACK_HEADER_WIDTH {
        return None;
    }
    let z = tl.zoom_px_per_frame.max(0.25);
    let frame = (tl.scroll_frame + ((x - TRACK_HEADER_WIDTH) / z).round() as i64).max(0);
    if y < RULER_HEIGHT {
        return Some(TimelineHit { frame, track_idx: None, clip_id: None });
    }
    let mut ty = RULER_HEIGHT + 4.0;
    for (ti, track) in tl.tracks.iter().enumerate() {
        if y >= ty && y < ty + track.height_px {
            let clip_id = track
                .clips
                .iter()
                .find(|c| frame >= c.start_frame && frame <= c.end_frame())
                .map(|c| c.id);
            return Some(TimelineHit { frame, track_idx: Some(ti), clip_id });
        }
        ty += track.height_px;
    }
    Some(TimelineHit { frame, track_idx: None, clip_id: None })
}

/// Paints 3-way DaVinci Resolve-style Lift / Gamma / Gain color wheels.
pub fn paint_color_wheels(ctx: &mut DrawCtx<'_>, grade: ColorGrade, theme: &ThemeTokens) {
    ctx.clear(Color::rgba(0.08, 0.09, 0.12, 1.0), 10.0);
    let labels = ["LIFT (Shadows)", "GAMMA (Mids)", "GAIN (Highlights)"];
    let offsets = [
        (grade.lift[0] - grade.lift[2], grade.lift[1]),
        (grade.gamma[0] - grade.gamma[2], grade.gamma[1]),
        ((grade.gain[0] - grade.gain[2]) * 0.5, (grade.gain[1] - 1.0) * 0.5),
    ];
    let spacing = ctx.rect.width / 3.0;
    let r = (spacing * 0.34).min(ctx.rect.height * 0.32).max(20.0);
    let cy = ctx.rect.height * 0.56;

    for i in 0..3 {
        let cx = spacing * (i as f32 + 0.5);
        ctx.text(cx - 52.0, 8.0, 104.0, 16.0, labels[i], 10.5, theme.foreground);
        ctx.circle(cx, cy, r, Color::rgba(0.14, 0.15, 0.20, 1.0));
        // Hue ring dots.
        for s in 0..12 {
            let a = (s as f32 / 12.0) * std::f32::consts::TAU;
            let hue_col = Color::rgba(
                (a.cos() * 0.5 + 0.5).clamp(0.15, 1.0),
                ((a - 2.1).cos() * 0.5 + 0.5).clamp(0.15, 1.0),
                ((a + 2.1).cos() * 0.5 + 0.5).clamp(0.15, 1.0),
                0.85,
            );
            ctx.circle(cx + a.cos() * (r - 4.0), cy + a.sin() * (r - 4.0), 3.0, hue_col);
        }
        // Crosshair + live reticle.
        ctx.line(cx - r * 0.6, cy, cx + r * 0.6, cy, 1.0, Color::rgba(0.32, 0.35, 0.42, 0.7));
        ctx.line(cx, cy - r * 0.6, cx, cy + r * 0.6, 1.0, Color::rgba(0.32, 0.35, 0.42, 0.7));
        let dx = (offsets[i].0 * r * 1.4).clamp(-r * 0.75, r * 0.75);
        let dy = (-offsets[i].1 * r * 1.4).clamp(-r * 0.75, r * 0.75);
        ctx.circle(cx + dx, cy + dy, 5.0, Color::WHITE);
    }
}

/// Paints a live RGB Parade waveform scope reacting to [`ColorGrade`] & playhead.
pub fn paint_rgb_scope(ctx: &mut DrawCtx<'_>, grade: ColorGrade, playhead_frame: i64) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.05, 0.06, 0.08, 1.0), 10.0);

    // IRE graticule lines (0, 25, 50, 75, 100).
    for step in 0..=4 {
        let gy = h - 14.0 - (step as f32 / 4.0) * (h - 28.0);
        ctx.line(10.0, gy, w - 10.0, gy, 1.0, Color::rgba(0.22, 0.25, 0.30, 0.65));
    }

    let samples = compute_rgb_parade(grade, playhead_frame, 28);
    let band_w = (w - 28.0) / 3.0;
    let channel_cols = [
        Color::rgba(0.98, 0.30, 0.30, 0.85),
        Color::rgba(0.30, 0.94, 0.48, 0.85),
        Color::rgba(0.34, 0.62, 1.0, 0.85),
    ];

    for ch in 0..3 {
        let bx0 = 14.0 + ch as f32 * band_w;
        let step_x = (band_w - 8.0) / samples.len() as f32;
        for (i, rgb) in samples.iter().enumerate() {
            let x = bx0 + i as f32 * step_x;
            let v = rgb[ch];
            let py = h - 14.0 - v * (h - 28.0);
            ctx.line(x, py - 4.0, x, py + 4.0, 2.0, channel_cols[ch]);
        }
    }
}
