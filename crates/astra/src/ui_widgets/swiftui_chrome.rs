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
mod tests {
    use super::*;
    use crate::{AstraApp, Constraints, StyleSheet};
    use astra_render::DrawCommand;
    use astra_widgets::ViewNode;
    use std::cell::Cell;
    use std::rc::Rc;

    fn build_node(view: impl View) -> ViewNode {
        let mut next_id = 1;
        view.into_node(&mut next_id)
    }

    fn contains_kind(node: &ViewNode, kind: &str) -> bool {
        node.kind == kind || node.children.iter().any(|c| contains_kind(c, kind))
    }

    fn contains_label(node: &ViewNode, label: &str) -> bool {
        node.label.as_deref() == Some(label)
            || node.children.iter().any(|c| contains_label(c, label))
    }

    fn viewport() -> Constraints {
        Constraints {
            max_width: 800.0,
            max_height: 480.0,
        }
    }

    #[test]
    fn form_container_section_and_labeled_content_compose_cleanly() {
        let theme = ThemeTokens::dark();
        let view = form_container(
            &theme,
            col![14.0;
                form_section(
                    &theme,
                    Some("DISPLAY"),
                    Some("Changes apply immediately across all windows."),
                    col![4.0;
                        labeled_content("Dark Mode", switch("Dark Mode", true)),
                        labeled_content("UI Scale", slider(1.0, 0.75, 1.5)),
                    ],
                ),
                form_section(
                    &theme,
                    None,
                    None,
                    labeled_content("Version", txt!("2.4.0").muted()),
                ),
            ],
        );

        let node = build_node(view);
        assert!(contains_label(&node, "DISPLAY"));
        assert!(contains_label(
            &node,
            "Changes apply immediately across all windows."
        ));
        assert!(contains_label(&node, "Dark Mode"));
        assert!(contains_label(&node, "UI Scale"));
        assert!(contains_label(&node, "Version"));
        assert!(contains_kind(&node, "Switch"));
        assert!(contains_kind(&node, "Slider"));
        assert!(contains_kind(&node, "Spacer"));
    }

    #[test]
    fn content_unavailable_view_renders_icon_copy_and_action() {
        let theme = ThemeTokens::light();
        let node = build_node(content_unavailable_view(
            &theme,
            "search",
            "No Results",
            "Check the spelling or try a new search.",
            button("Clear Filter").style(ButtonStyle::Primary),
        ));

        assert!(contains_kind(&node, "Icon"));
        assert!(contains_label(&node, "search"));
        assert!(contains_label(&node, "No Results"));
        assert!(contains_label(
            &node,
            "Check the spelling or try a new search."
        ));
        assert!(contains_label(&node, "Clear Filter"));
        assert!(contains_kind(&node, "Button"));
    }

    #[test]
    fn inspector_layout_toggles_trailing_pane_and_divider() {
        let theme = ThemeTokens::dark();

        let open = build_node(inspector_layout(
            &theme,
            true,
            260.0,
            text("Canvas"),
            text("Properties"),
        ));
        assert!(contains_label(&open, "Canvas"));
        assert!(contains_label(&open, "Properties"));
        assert!(contains_kind(&open, "VDivider"));

        let closed = build_node(inspector_layout(
            &theme,
            false,
            260.0,
            text("Canvas"),
            text("Properties"),
        ));
        assert!(contains_label(&closed, "Canvas"));
        assert!(!contains_label(&closed, "Properties"));
        assert!(!contains_kind(&closed, "VDivider"));
    }

    #[test]
    fn timeline_scheduler_enforces_cadence_and_stop() {
        let mut sec = TimelineScheduler::new(TimelineSchedule::EverySecond);
        assert!(sec.should_tick(0.0));
        assert_eq!(sec.tick_count(), 1);
        assert!(!sec.should_tick(0.5));
        assert!(!sec.should_tick(0.99));
        assert!(sec.should_tick(1.0));
        assert_eq!(sec.tick_count(), 2);
        assert!(!sec.should_tick(f32::NAN));
        assert!(!sec.should_tick(-1.0));

        sec.stop();
        assert!(sec.is_stopped());
        assert!(!sec.should_tick(5.0));
        assert_eq!(sec.tick_count(), 2);

        let mut periodic = TimelineScheduler::new(TimelineSchedule::Periodic(0.25));
        assert!(periodic.should_tick(0.0));
        assert!(!periodic.should_tick(0.1));
        assert!(periodic.should_tick(0.25));
        assert!(periodic.should_tick(0.5));
        assert_eq!(periodic.tick_count(), 3);

        let mut frame = TimelineScheduler::new(TimelineSchedule::AnimationFrame);
        assert!(frame.should_tick(0.0));
        assert!(frame.should_tick(0.016));
        assert!(frame.should_tick(0.032));
        assert_eq!(frame.tick_count(), 3);
    }

    #[test]
    fn async_image_renders_all_three_phases() {
        let theme = ThemeTokens::dark();

        let empty = build_node(async_image(&theme, AsyncImagePhase::Empty, 160.0, 90.0));
        assert!(contains_kind(&empty, "Skeleton"));
        assert!(!contains_kind(&empty, "Image"));

        let success = build_node(async_image(
            &theme,
            AsyncImagePhase::Success {
                texture_id: 42,
                width: 320.0,
                height: 180.0,
            },
            160.0,
            90.0,
        ));
        assert!(contains_kind(&success, "Image"));
        assert!(!contains_kind(&success, "Skeleton"));

        let failure = build_node(async_image(
            &theme,
            AsyncImagePhase::Failure("404 Not Found".to_owned()),
            160.0,
            90.0,
        ));
        assert!(contains_kind(&failure, "Icon"));
        assert!(contains_label(&failure, "alert-triangle"));
        assert!(contains_label(&failure, "404 Not Found"));
        assert!(!contains_kind(&failure, "Skeleton"));
        assert!(!contains_kind(&failure, "Image"));
    }

    #[test]
    fn control_group_groups_controls_in_themed_strip() {
        let theme = ThemeTokens::dark();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            control_group(
                &theme,
                row![4.0;
                    button("Cut"),
                    button("Copy"),
                    button("Paste"),
                ],
            ),
            viewport(),
        );

        let dl = app.display_list();
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::RoundedRect { .. })));
        assert!(dl
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::RoundedBorder { .. })));
    }

    #[test]
    fn disclosure_group_toggles_content_and_fires_on_toggle() {
        let theme = ThemeTokens::dark();

        let collapsed = build_node(disclosure_group(
            &theme,
            "Advanced Options",
            false,
            || {},
            text("Hidden Details"),
        ));
        assert!(contains_label(&collapsed, "Advanced Options"));
        assert!(contains_label(&collapsed, "chevron-right"));
        assert!(!contains_label(&collapsed, "Hidden Details"));
        assert!(!contains_kind(&collapsed, "Divider"));

        let expanded = build_node(disclosure_group(
            &theme,
            "Advanced Options",
            true,
            || {},
            text("Visible Details"),
        ));
        assert!(contains_label(&expanded, "Advanced Options"));
        assert!(contains_label(&expanded, "chevron-down"));
        assert!(contains_label(&expanded, "Visible Details"));
        assert!(contains_kind(&expanded, "Divider"));

        let toggled = Rc::new(Cell::new(false));
        let toggled_clone = Rc::clone(&toggled);
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            disclosure_group(
                &theme,
                "Advanced Options",
                false,
                move || toggled_clone.set(true),
                text("Hidden Details"),
            ),
            viewport(),
        );

        let targets = app.hit_targets.targets().to_vec();
        assert!(!targets.is_empty());
        for target in &targets {
            let cx = target.rect.x + target.rect.width * 0.5;
            let cy = target.rect.y + target.rect.height * 0.5;
            if let Some(id) = app.pointer_click(cx, cy) {
                invoke_click_handler(&id);
            }
        }
        assert!(toggled.get(), "disclosure_group on_toggle callback should fire");
    }
}
