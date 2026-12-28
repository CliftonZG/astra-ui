use super::{with_alpha, CalloutSeverity};
use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

// ── 4. Inline Callout / Empty / Error Banners ─────────────────────────────────

/// Non-modal inline callout/alert banner (`Info`, `Success`, `Warning`, `Error`).
#[must_use]
pub fn callout_banner(
    theme: &ThemeTokens,
    severity: CalloutSeverity,
    title: &str,
    message: &str,
) -> impl View {
    let accent = severity.color(theme);
    container(
        row![12.0;
            container(spacer()).width(3.0).height(32.0).rounded(theme.radius_pill()).background(accent),
            icon(severity.icon_name(), 16.0),
            col![2.0;
                txt!("{}", title).font_size(13.0).bold(),
                txt!("{}", message).font_size(12.0).muted().wrap(true),
            ]
            .flex_grow(1.0),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(14.0, 11.0)
    .rounded(theme.radius_md())
    .background(with_alpha(accent, 0.12))
    .border(1.0, with_alpha(accent, 0.35))
    .fill_width()
}

/// Inline empty-state banner (non-modal).
#[must_use]
pub fn empty_state_banner(theme: &ThemeTokens, title: &str, message: &str) -> impl View {
    callout_banner(theme, CalloutSeverity::Info, title, message)
}

/// Inline error-state banner (non-modal).
#[must_use]
pub fn error_state_banner(theme: &ThemeTokens, title: &str, message: &str) -> impl View {
    callout_banner(theme, CalloutSeverity::Error, title, message)
}

// ── 5. Fine-Grained Controls (TimePicker, ComboBox, Meter/Gauge) ──────────────

/// 24-hour / 12-hour time picker state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimePickerState {
    pub hour: u8,
    pub minute: u8,
    pub is_24h: bool,
}

impl TimePickerState {
    #[must_use]
    pub fn new(hour: u8, minute: u8, is_24h: bool) -> Self {
        Self {
            hour: hour % 24,
            minute: minute % 60,
            is_24h,
        }
    }

    pub fn add_hours(&mut self, delta: i16) {
        self.hour = (i16::from(self.hour) + delta).rem_euclid(24) as u8;
    }

    pub fn add_minutes(&mut self, delta: i16) {
        let total = i16::from(self.hour) * 60 + i16::from(self.minute) + delta;
        let wrapped = total.rem_euclid(24 * 60);
        self.hour = (wrapped / 60) as u8;
        self.minute = (wrapped % 60) as u8;
    }

    #[must_use]
    pub fn formatted(&self) -> String {
        if self.is_24h {
            format!("{:02}:{:02}", self.hour, self.minute)
        } else {
            let suffix = if self.hour >= 12 { "PM" } else { "AM" };
            let h12 = match self.hour % 12 {
                0 => 12,
                h => h,
            };
            format!("{:02}:{:02} {}", h12, self.minute, suffix)
        }
    }
}

/// Declarative time picker pill with hour/minute increment controls.
#[must_use]
pub fn time_picker(
    theme: &ThemeTokens,
    state: TimePickerState,
    on_step_hour: impl Fn(i16) + Clone + 'static,
    on_step_min: impl Fn(i16) + Clone + 'static,
) -> impl View {
    let h_up = on_step_hour.clone();
    let m_up = on_step_min.clone();
    container(
        row![8.0;
            button("-1h").style(ButtonStyle::Ghost).on_click(move || on_step_hour(-1)),
            txt!("{}", state.formatted()).font_size(14.0).bold(),
            button("+1h").style(ButtonStyle::Ghost).on_click(move || h_up(1)),
            button("-5m").style(ButtonStyle::Ghost).on_click(move || on_step_min(-5)),
            button("+5m").style(ButtonStyle::Ghost).on_click(move || m_up(5)),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(10.0, 6.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
}

/// Typeahead `ComboBox` / `MultiSelect` state.
#[derive(Debug, Clone, Default)]
pub struct ComboBoxState {
    pub query: String,
    pub options: Vec<String>,
    pub selected: Vec<String>,
    pub multi_select: bool,
}

impl ComboBoxState {
    #[must_use]
    pub fn new(options: Vec<String>, multi_select: bool) -> Self {
        Self {
            query: String::new(),
            options,
            selected: Vec::new(),
            multi_select,
        }
    }

    #[must_use]
    pub fn filtered_options(&self) -> Vec<&str> {
        let q = self.query.trim().to_ascii_lowercase();
        self.options
            .iter()
            .filter(|o| q.is_empty() || o.to_ascii_lowercase().contains(&q))
            .map(String::as_str)
            .collect()
    }

    pub fn toggle(&mut self, option: &str) {
        if let Some(pos) = self.selected.iter().position(|s| s == option) {
            self.selected.remove(pos);
        } else {
            if !self.multi_select {
                self.selected.clear();
            }
            self.selected.push(option.to_owned());
        }
    }
}

/// Declarative `ComboBox` / `MultiSelect` chip + filtered options panel.
#[must_use]
pub fn combo_box(
    theme: &ThemeTokens,
    state: &ComboBoxState,
    on_toggle: impl Fn(String) + Clone + 'static,
) -> impl View {
    let mut chips = hstack(6.0);
    for sel in &state.selected {
        chips = chips.push(
            container(txt!("{}", sel).font_size(11.0).bold().color(theme.accent))
                .pad_xy(8.0, 3.0)
                .rounded(theme.radius_pill())
                .background(with_alpha(theme.accent, 0.16)),
        );
    }

    let mut list = vstack(4.0);
    for opt in state.filtered_options() {
        let picked = state.selected.iter().any(|s| s == opt);
        let cb = on_toggle.clone();
        let val = opt.to_owned();
        list = list.push(
            container(
                row![8.0;
                    dot(6.0).background(if picked { theme.accent } else { theme.border() }),
                    txt!("{}", opt).font_size(12.5),
                ]
                .align_items(CrossAlign::Center),
            )
            .pad_xy(10.0, 6.0)
            .rounded(theme.radius_sm())
            .background(if picked {
                with_alpha(theme.accent, 0.14)
            } else {
                Color::rgba(0.0, 0.0, 0.0, 0.0)
            })
            .fill_width()
            .on_click(move || cb(val.clone())),
        );
    }

    container(
        col![8.0;
            chips,
            divider(),
            list.fill_width(),
        ]
        .fill_width(),
    )
    .pad(12.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
    .fill_width()
}

/// OS telemetry `Meter` / `Gauge` (CPU, battery, storage, VRAM) with threshold coloring.
#[must_use]
pub fn meter_gauge(
    theme: &ThemeTokens,
    label: &str,
    value: f32,
    max: f32,
    unit: &str,
) -> impl View {
    meter_gauge_styled(theme, label, value, max, unit, false)
}

/// OS telemetry `Meter` / `Gauge` using a neutral theme accent color instead of warning/danger thresholds.
#[must_use]
pub fn meter_gauge_accent(
    theme: &ThemeTokens,
    label: &str,
    value: f32,
    max: f32,
    unit: &str,
) -> impl View {
    meter_gauge_styled(theme, label, value, max, unit, true)
}

fn meter_gauge_styled(
    theme: &ThemeTokens,
    label: &str,
    value: f32,
    max: f32,
    unit: &str,
    neutral_accent: bool,
) -> impl View {
    let frac = if max > 0.0 {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_color = if neutral_accent {
        theme.accent
    } else if frac >= 0.85 {
        theme.danger()
    } else if frac >= 0.65 {
        theme.warning()
    } else {
        theme.success()
    };

    container(
        col![6.0;
            row![8.0;
                txt!("{}", label).font_size(12.0).semibold().flex_grow(1.0),
                txt!("{:.0} / {:.0} {}", value, max, unit).font_size(11.5).muted(),
            ]
            .align_items(CrossAlign::Center)
            .fill_width(),
            progress_bar(frac).color(bar_color),
        ]
        .fill_width(),
    )
    .pad_xy(12.0, 10.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
    .fill_width()
}

