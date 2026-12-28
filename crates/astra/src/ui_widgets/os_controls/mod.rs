//! Opt-in OS-expected primitives:
//! - Secure / masked inputs (`PasswordFieldState`, `password_field`, `OtpPinState`, `otp_pin_field`)
//! - Navigation & wayfinding (`breadcrumb`, `pagination`, `stepper`)
//! - System / shell chrome (`FilePickerRequest`, `SystemTrayConfig`, `NotificationCenterState`, `notification_center`, reusable `CommandPaletteState`, `command_palette`)
//! - Feedback & callout banners (`CalloutSeverity`, `callout_banner`, `empty_state_banner`, `error_state_banner`)
//! - Fine-grained controls (`TimePickerState`, `time_picker`, `ComboBoxState`, `combo_box`, `meter_gauge`)


mod chrome;
mod controls;
pub use chrome::*;
pub use controls::*;


use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

// ── 1. Secure / Masked Inputs ─────────────────────────────────────────────────

/// State for a secure password field with optional reveal toggle and paste/autofill hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordFieldState {
    pub value: String,
    pub revealed: bool,
    pub autofill_hint: Option<String>,
}

impl Default for PasswordFieldState {
    fn default() -> Self {
        Self::new()
    }
}

impl PasswordFieldState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            value: String::new(),
            revealed: false,
            autofill_hint: Some("current-password".to_owned()),
        }
    }

    pub fn toggle_reveal(&mut self) {
        self.revealed = !self.revealed;
    }

    /// Returns masked bullet string when hidden or raw text when revealed.
    #[must_use]
    pub fn display_text(&self) -> String {
        if self.revealed {
            self.value.clone()
        } else {
            "•".repeat(self.value.chars().count())
        }
    }
}

/// Declarative password input with masked bullet display and reveal toggle button.
#[must_use]
pub fn password_field(
    theme: &ThemeTokens,
    state: &PasswordFieldState,
    placeholder: &str,
    on_toggle_reveal: impl Fn() + 'static,
) -> impl View {
    let shown = if state.value.is_empty() {
        placeholder.to_owned()
    } else {
        state.display_text()
    };
    let toggle_label = if state.revealed { "Hide" } else { "Show" };
    let text_col = if state.value.is_empty() {
        theme.muted_foreground()
    } else {
        theme.foreground
    };

    container(
        row![10.0;
            txt!("{}", shown).font_size(13.0).color(text_col).flex_grow(1.0),
            button(toggle_label)
                .style(ButtonStyle::Ghost)
                .on_click(on_toggle_reveal),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(12.0, 8.0)
    .rounded(theme.radius_sm())
    .background(theme.surface)
    .border(1.0, theme.border())
    .fill_width()
}

/// Fixed-length OTP / PIN entry state supporting single-digit entry and bulk paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtpPinState {
    pub length: usize,
    pub digits: Vec<char>,
    pub masked: bool,
}

impl OtpPinState {
    #[must_use]
    pub fn new(length: usize, masked: bool) -> Self {
        Self {
            length: length.clamp(4, 12),
            digits: Vec::new(),
            masked,
        }
    }

    /// Appends numeric/alphanumeric characters from typed input or clipboard paste.
    pub fn push_str(&mut self, input: &str) {
        for ch in input.chars().filter(|c| c.is_ascii_alphanumeric()) {
            if self.digits.len() >= self.length {
                break;
            }
            self.digits.push(ch);
        }
    }

    pub fn backspace(&mut self) {
        self.digits.pop();
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.digits.len() == self.length
    }

    #[must_use]
    pub fn code(&self) -> String {
        self.digits.iter().collect()
    }
}

/// Declarative OTP / PIN digit cell row.
#[must_use]
pub fn otp_pin_field(theme: &ThemeTokens, state: &OtpPinState) -> impl View {
    let mut cells = hstack(8.0);
    for i in 0..state.length {
        let ch = state.digits.get(i).copied();
        let active = i == state.digits.len();
        let label = match ch {
            Some(_) if state.masked => "•".to_owned(),
            Some(c) => c.to_string(),
            None => String::new(),
        };
        let border = if active { theme.accent } else { theme.border() };
        cells = cells.push(
            container(txt!("{}", label).font_size(18.0).bold())
                .size(40.0, 46.0)
                .rounded(theme.radius_sm())
                .background(theme.surface)
                .border(if active { 1.5 } else { 1.0 }, border),
        );
    }
    cells.align_items(CrossAlign::Center)
}

// ── 2. Navigation & Wayfinding ────────────────────────────────────────────────

/// Breadcrumb trail (`Home / Settings / Runtime`) with clickable ancestor segments.
#[must_use]
pub fn breadcrumb(
    theme: &ThemeTokens,
    segments: &[&str],
    on_select: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let mut bar = hstack(6.0);
    let last = segments.len().saturating_sub(1);
    for (i, &seg) in segments.iter().enumerate() {
        let is_last = i == last;
        if i > 0 {
            bar = bar.push(txt!("/").font_size(12.0).muted());
        }
        if is_last {
            bar = bar.push(txt!("{}", seg).font_size(12.5).semibold().color(theme.foreground));
        } else {
            let cb = on_select.clone();
            bar = bar.push(
                container(txt!("{}", seg).font_size(12.5).muted())
                    .pad_xy(4.0, 2.0)
                    .rounded(4.0)
                    .on_click(move || cb(i)),
            );
        }
    }
    bar.align_items(CrossAlign::Center)
}

/// Compact pagination control (`Prev  1  2  3  Next`) with 0-indexed `current_page`.
#[must_use]
pub fn pagination(
    theme: &ThemeTokens,
    current_page: usize,
    total_pages: usize,
    on_page: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let total = total_pages.max(1);
    let cur = current_page.min(total - 1);
    let prev_cb = on_page.clone();
    let next_cb = on_page.clone();

    let mut bar = hstack(6.0).push(
        button("Prev")
            .style(ButtonStyle::Secondary)
            .on_click(move || prev_cb(cur.saturating_sub(1))),
    );

    let start = cur.saturating_sub(2);
    let end = (start + 5).min(total);
    for p in start..end {
        let cb = on_page.clone();
        let active = p == cur;
        bar = bar.push(
            container(
                txt!("{}", p + 1)
                    .font_size(12.0)
                    .bold()
                    .color(if active { Color::WHITE } else { theme.foreground }),
            )
            .pad_xy(10.0, 6.0)
            .rounded(theme.radius_sm())
            .background(if active { theme.accent } else { theme.surface })
            .border(1.0, if active { theme.accent } else { theme.border() })
            .on_click(move || cb(p)),
        );
    }

    bar = bar.push(
        button("Next")
            .style(ButtonStyle::Secondary)
            .on_click(move || next_cb((cur + 1).min(total - 1))),
    );
    bar.align_items(CrossAlign::Center)
}

/// Multi-step wizard / `Stepper` indicator with completed, active, and upcoming states.
#[must_use]
pub fn stepper(theme: &ThemeTokens, steps: &[&str], active_step: usize) -> impl View {
    let mut bar = hstack(10.0);
    for (i, &label) in steps.iter().enumerate() {
        let done = i < active_step;
        let active = i == active_step;
        let circle_bg = if done {
            theme.success()
        } else if active {
            theme.accent
        } else {
            theme.surface
        };
        let badge = container(
            txt!("{}", if done { "✓".to_owned() } else { format!("{}", i + 1) })
                .font_size(11.0)
                .bold()
                .color(if done || active { Color::WHITE } else { theme.muted_foreground() }),
        )
        .pad_xy(8.0, 4.0)
        .rounded(theme.radius_pill())
        .background(circle_bg)
        .border(1.0, if done || active { circle_bg } else { theme.border() });

        let step_view = row![8.0;
            badge,
            txt!("{}", label)
                .font_size(12.5)
                .semibold()
                .color(if active || done { theme.foreground } else { theme.muted_foreground() }),
        ]
        .align_items(CrossAlign::Center);

        if i > 0 {
            bar = bar.push(
                container(spacer())
                    .height(2.0)
                    .flex_grow(1.0)
                    .background(if done { theme.success() } else { theme.border() }),
            );
        }
        bar = bar.push(step_view);
    }
    bar.align_items(CrossAlign::Center).fill_width()
}


#[cfg(test)]
mod tests;
