#![forbid(unsafe_code)]
//! Opt-in rich media, lightweight SVG path rendering, and variable font descriptors.
//!
//! All rendering uses Astra's retained `DisplayList` (`DrawCommand::Line`,
//! `DrawCommand::CubicBezier`) and `canvas_view` / `image_view`, so widgets work
//! identically across `wgpu`, Metal, and software backends with zero unsafe code
//! and zero extra dependencies.

mod fonts;
mod svg;
pub use fonts::*;
pub use svg::*;
#[cfg(test)]
use svg::emit_svg_segments;



use crate::prelude::*;
use crate::ui_widgets::rich_widgets::ImageFit;
use astra_render::ColorRgba;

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


#[cfg(test)]
mod tests;
