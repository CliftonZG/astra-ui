#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired ergonomic views and application chrome built on
//! [`ThemeTokens`] and [`crate::prelude`].
//!
//! Provides high-level grouped form layouts (`form_container`, `form_section`,
//! `labeled_content`), empty/unavailable states (`content_unavailable_view`),
//! trailing contextual inspector panes (`inspector_layout`), periodic timeline
//! scheduling (`TimelineSchedule`, `TimelineScheduler`), phased async image
//! rendering (`AsyncImagePhase`, `async_image`), and grouped/collapsible
//! controls (`control_group`, `disclosure_group`).



use crate::prelude::*;
use crate::ui_widgets::rich_widgets::ImageFit;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a.clamp(0.0, 1.0))
}

fn sanitize_f32(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

// ---------------------------------------------------------------------------
// Forms: LabeledContent, Form Section, Form Container
// ---------------------------------------------------------------------------

/// SwiftUI-style `LabeledContent` row pairing a left-aligned label with a
/// right-aligned control (switch, slider, button, value text, etc.).
#[must_use]
pub fn labeled_content(label: &str, control: impl View + 'static) -> impl View {
    container(
        row![12.0;
            text(label).font_size(13.0).semibold(),
            spacer(),
            control,
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(0.0, 6.0)
    .fill_width()
}

/// SwiftUI-style grouped `Section` with optional muted header and footer captions
/// framing a bordered card of stacked rows (e.g. `col![6.0; labeled_content(...), ...]`).
#[must_use]
pub fn form_section(
    theme: &ThemeTokens,
    header: Option<&str>,
    footer: Option<&str>,
    rows: impl View + 'static,
) -> impl View {
    let header_text = header.filter(|s| !s.is_empty());
    let footer_text = footer.filter(|s| !s.is_empty());

    col![6.0;
        if let Some(h) = header_text {
            container(
                text(h)
                    .font_size(11.0)
                    .bold()
                    .muted()
                    .letter_spacing(0.6),
            )
            .pad_edges(0.0, 4.0, 0.0, 4.0)
            .fill_width()
        },
        container(rows)
            .pad_xy(14.0, 10.0)
            .rounded(theme.radius_md())
            .background(with_alpha(theme.surface, 0.82))
            .border(1.0, theme.border())
            .fill_width(),
        if let Some(f) = footer_text {
            container(text(f).font_size(11.0).muted().line_height(16.0))
                .pad_edges(0.0, 4.0, 0.0, 4.0)
                .fill_width()
        },
    ]
    .fill_width()
}

/// SwiftUI-style grouped `Form` surface wrapping one or more [`form_section`] blocks.
#[must_use]
pub fn form_container(theme: &ThemeTokens, sections: impl View + 'static) -> impl View {
    container(sections)
        .pad(16.0)
        .rounded(theme.radius_lg())
        .background(with_alpha(theme.background, 0.92))
        .border(1.0, theme.border())
        .fill_width()
}

// ---------------------------------------------------------------------------
// ContentUnavailableView
// ---------------------------------------------------------------------------

/// SwiftUI-style `ContentUnavailableView` for empty lists, search misses, or
/// offline states, featuring an icon medallion, title, muted description, and
/// generic action slot (pass a `button(...)`, `spacer()`, etc.).
#[must_use]
pub fn content_unavailable_view(
    theme: &ThemeTokens,
    icon_name: &str,
    title: &str,
    description: &str,
    action: impl View + 'static,
) -> impl View {
    let icon_badge = container(icon(icon_name, 26.0).color(theme.muted_foreground()))
        .pad(14.0)
        .rounded(theme.radius_pill())
        .background(with_alpha(theme.surface, 0.90))
        .border(1.0, theme.border());

    container(
        col![10.0;
            icon_badge,
            text(title)
                .font_size(16.0)
                .bold()
                .text_align(TextAlignMode::Center),
            if !description.is_empty() {
                text(description)
                    .font_size(12.5)
                    .muted()
                    .line_height(18.0)
                    .text_align(TextAlignMode::Center)
            },
            container(action).pad_edges(6.0, 0.0, 0.0, 0.0),
        ]
        .align_items(CrossAlign::Center)
        .justify_content(MainJustify::Center)
        .fill_width(),
    )
    .pad_xy(28.0, 32.0)
    .rounded(theme.radius_lg())
    .background(with_alpha(theme.surface, 0.58))
    .border(1.0, theme.border())
    .fill_width()
}

// ---------------------------------------------------------------------------
// Inspector Layout (SwiftUI `.inspector(isPresented:)`)
// ---------------------------------------------------------------------------

/// Trailing toggleable contextual side panel layout matching SwiftUI's
/// `.inspector(isPresented:)` modifier.
///
/// When `show_inspector` is `true`, renders a vertical hairline divider and the
/// trailing `inspector_pane` at `inspector_width`. When `false`, only
/// `main_content` is mounted.
#[must_use]
pub fn inspector_layout(
    theme: &ThemeTokens,
    show_inspector: bool,
    inspector_width: f32,
    main_content: impl View + 'static,
    inspector_pane: impl View + 'static,
) -> impl View {
    let width = sanitize_f32(inspector_width, 280.0).max(0.0);
    let main_slot = container(main_content).flex_grow(1.0).fill_height();

    row![0.0;
        main_slot,
        if show_inspector {
            row![0.0;
                vertical_divider(),
                container(inspector_pane)
                    .width(width)
                    .pad(12.0)
                    .background(with_alpha(theme.surface, 0.84))
                    .fill_height(),
            ]
            .fill_height()
        },
    ]
    .fill_max_size()
}

// ---------------------------------------------------------------------------
// TimelineSchedule & TimelineScheduler (SwiftUI `TimelineView` driver)
// ---------------------------------------------------------------------------

/// Cadence policy for [`TimelineScheduler`], modeled after SwiftUI `TimelineSchedule`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimelineSchedule {
    /// Ticks once every `1.0` second.
    EverySecond,
    /// Ticks every `interval_secs` seconds (clamped to `>= 0.0`).
    Periodic(f32),
    /// Ticks on every frame / poll while active.
    AnimationFrame,
}

impl TimelineSchedule {
    /// Returns the minimum interval between ticks in seconds (`0.0` for `AnimationFrame`).
    #[must_use]
    pub fn interval_secs(&self) -> f32 {
        match *self {
            Self::EverySecond => 1.0,
            Self::Periodic(secs) => sanitize_f32(secs, 0.0).max(0.0),
            Self::AnimationFrame => 0.0,
        }
    }
}

/// Pure, non-blocking cadence tracker that decides when a timeline-driven view
/// should refresh given monotonic `elapsed_secs`.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineScheduler {
    schedule: TimelineSchedule,
    last_tick_secs: Option<f32>,
    tick_count: u64,
    stopped: bool,
}

impl TimelineScheduler {
    /// Creates an active scheduler for `schedule`.
    #[must_use]
    pub fn new(schedule: TimelineSchedule) -> Self {
        Self {
            schedule,
            last_tick_secs: None,
            tick_count: 0,
            stopped: false,
        }
    }

    /// Returns the configured [`TimelineSchedule`].
    #[must_use]
    pub fn schedule(&self) -> TimelineSchedule {
        self.schedule
    }

    /// Returns whether [`Self::stop`] has been called.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Stops future ticks; [`Self::should_tick`] will return `false` until resumed.
    pub fn stop(&mut self) {
        self.stopped = true;
    }

    /// Resumes ticking after [`Self::stop`].
    pub fn resume(&mut self) {
        self.stopped = false;
    }

    /// Resets tick history and count while preserving the schedule and running state.
    pub fn reset(&mut self) {
        self.last_tick_secs = None;
        self.tick_count = 0;
    }

    /// Returns total ticks emitted so far.
    #[must_use]
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Returns the `elapsed_secs` timestamp of the most recent tick, if any.
    #[must_use]
    pub fn last_tick_secs(&self) -> Option<f32> {
        self.last_tick_secs
    }

    /// Evaluates whether a tick should fire at `elapsed_secs`, updating internal
    /// state and incrementing [`Self::tick_count`] when returning `true`.
    pub fn should_tick(&mut self, elapsed_secs: f32) -> bool {
        if self.stopped || !elapsed_secs.is_finite() || elapsed_secs < 0.0 {
            return false;
        }

        let interval = self.schedule.interval_secs();
        let due = match self.schedule {
            TimelineSchedule::AnimationFrame => true,
            TimelineSchedule::EverySecond | TimelineSchedule::Periodic(_) => {
                if interval <= 0.0 {
                    true
                } else {
                    match self.last_tick_secs {
                        None => true,
                        Some(last) => {
                            let delta = elapsed_secs - last;
                            delta >= 0.0 && delta + 1e-6 >= interval
                        }
                    }
                }
            }
        };

        if due {
            self.last_tick_secs = Some(elapsed_secs);
            self.tick_count = self.tick_count.saturating_add(1);
        }
        due
    }
}

// ---------------------------------------------------------------------------
// AsyncImagePhase & async_image
// ---------------------------------------------------------------------------

/// Loading lifecycle phase for [`async_image`], mirroring SwiftUI's `AsyncImagePhase`.
#[derive(Debug, Clone, PartialEq)]
pub enum AsyncImagePhase {
    /// Image is still loading; renders a shimmer [`skeleton`] placeholder.
    Empty,
    /// Image loaded successfully; renders an [`ImageView`] backed by `texture_id`.
    Success {
        texture_id: u64,
        width: f32,
        height: f32,
    },
    /// Image failed to load; renders a themed error box with the failure reason.
    Failure(String),
}

/// SwiftUI-style `AsyncImage` view displaying a shimmer skeleton while `Empty`,
/// a cover-fitted [`ImageView`] on `Success`, and a themed error box on `Failure`.
#[must_use]
pub fn async_image(
    theme: &ThemeTokens,
    phase: AsyncImagePhase,
    width: f32,
    height: f32,
) -> impl View {
    let w = sanitize_f32(width, 120.0).max(1.0);
    let h = sanitize_f32(height, 120.0).max(1.0);
    let radius = theme.radius_md();
    let danger = theme.danger();

    let (is_empty, success_data, failure_msg) = match phase {
        AsyncImagePhase::Empty => (true, None, String::new()),
        AsyncImagePhase::Success {
            texture_id,
            width: img_w,
            height: img_h,
        } => (false, Some((texture_id, img_w, img_h)), String::new()),
        AsyncImagePhase::Failure(msg) => (false, None, msg),
    };

    either_view(
        is_empty,
        move || {
            container(skeleton(w, h))
                .width(w)
                .height(h)
                .rounded(radius)
        },
        move || {
            either_view(
                success_data.is_some(),
                move || {
                    let (texture_id, img_w, img_h) = success_data.unwrap_or((0, w, h));
                    let eff_w = if img_w.is_finite() && img_w > 0.0 {
                        img_w
                    } else {
                        w
                    };
                    let eff_h = if img_h.is_finite() && img_h > 0.0 {
                        img_h
                    } else {
                        h
                    };
                    container(image_view(texture_id, eff_w, eff_h).fit(ImageFit::Cover))
                        .width(w)
                        .height(h)
                        .rounded(radius)
                },
                move || {
                    let message = if failure_msg.is_empty() {
                        "Failed to load image".to_owned()
                    } else {
                        failure_msg
                    };
                    container(
                        col![4.0;
                            icon("alert-triangle", 18.0).color(danger),
                            txt!("{}", message)
                                .font_size(11.0)
                                .color(danger)
                                .text_align(TextAlignMode::Center),
                        ]
                        .align_items(CrossAlign::Center)
                        .justify_content(MainJustify::Center)
                        .fill_max_size(),
                    )
                    .width(w)
                    .height(h)
                    .pad(8.0)
                    .rounded(radius)
                    .background(with_alpha(danger, 0.12))
                    .border(1.0, with_alpha(danger, 0.45))
                },
            )
        },
    )
}

// ---------------------------------------------------------------------------
// ControlGroup & DisclosureGroup
// ---------------------------------------------------------------------------

/// SwiftUI-style `ControlGroup` clustering related controls in a compact,
/// bordered horizontal surface strip.
#[must_use]
pub fn control_group(theme: &ThemeTokens, items: impl View + 'static) -> impl View {
    container(row![6.0; items].align_items(CrossAlign::Center))
        .pad_xy(6.0, 4.0)
        .rounded(theme.radius_md())
        .background(with_alpha(theme.surface, 0.86))
        .border(1.0, theme.border())
}

/// SwiftUI-style `DisclosureGroup` with a clickable chevron header that reveals
/// or hides `content` based on `expanded`.
#[must_use]
pub fn disclosure_group(
    theme: &ThemeTokens,
    label: &str,
    expanded: bool,
    on_toggle: impl Fn() + 'static,
    content: impl View + 'static,
) -> impl View {
    let chevron = if expanded {
        "chevron-down"
    } else {
        "chevron-right"
    };

    let header = container(
        row![8.0;
            icon(chevron, 14.0).color(theme.muted_foreground()),
            text(label).font_size(13.0).semibold(),
            spacer(),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(12.0, 9.0)
    .hover_background(with_alpha(theme.foreground, 0.05))
    .role(SemanticsRoleTag::Button)
    .a11y_label(label)
    .on_click(on_toggle)
    .fill_width();

    container(
        col![0.0;
            header,
            if expanded {
                col![0.0;
                    divider(),
                    container(content)
                        .pad_edges(8.0, 12.0, 10.0, 12.0)
                        .fill_width(),
                ]
                .fill_width()
            },
        ]
        .fill_width(),
    )
    .rounded(theme.radius_md())
    .background(with_alpha(theme.surface, 0.78))
    .border(1.0, theme.border())
    .fill_width()
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------


#[cfg(test)]
mod tests;
