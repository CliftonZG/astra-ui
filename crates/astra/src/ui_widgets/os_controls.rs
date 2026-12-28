//! Opt-in OS-expected primitives:
//! - Secure / masked inputs (`PasswordFieldState`, `password_field`, `OtpPinState`, `otp_pin_field`)
//! - Navigation & wayfinding (`breadcrumb`, `pagination`, `stepper`)
//! - System / shell chrome (`FilePickerRequest`, `SystemTrayConfig`, `NotificationCenterState`, `notification_center`, reusable `CommandPaletteState`, `command_palette`)
//! - Feedback & callout banners (`CalloutSeverity`, `callout_banner`, `empty_state_banner`, `error_state_banner`)
//! - Fine-grained controls (`TimePickerState`, `time_picker`, `ComboBoxState`, `combo_box`, `meter_gauge`)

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

// ── 3. System / Shell Chrome ──────────────────────────────────────────────────

/// File extension filter for native-style file picker requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFilter {
    pub label: String,
    pub extensions: Vec<String>,
}

/// Declarative file/folder picker descriptor (consumed by platform dialog adapters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePickerRequest {
    pub title: String,
    pub directory_only: bool,
    pub allow_multiple: bool,
    pub filters: Vec<FileFilter>,
}

impl FilePickerRequest {
    #[must_use]
    pub fn open_file(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            directory_only: false,
            allow_multiple: false,
            filters: Vec::new(),
        }
    }

    #[must_use]
    pub fn pick_folder(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            directory_only: true,
            allow_multiple: false,
            filters: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_filter(mut self, label: impl Into<String>, exts: &[&str]) -> Self {
        self.filters.push(FileFilter {
            label: label.into(),
            extensions: exts.iter().map(|s| (*s).to_owned()).collect(),
        });
        self
    }
}

/// Menu item inside a [`SystemTrayConfig`] status-bar menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

/// Cross-platform OS system-tray / macOS menu-bar icon descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemTrayConfig {
    pub icon_name: String,
    pub tooltip: String,
    pub menu_items: Vec<TrayMenuItem>,
}

impl SystemTrayConfig {
    #[must_use]
    pub fn new(icon_name: impl Into<String>, tooltip: impl Into<String>) -> Self {
        Self {
            icon_name: icon_name.into(),
            tooltip: tooltip.into(),
            menu_items: Vec::new(),
        }
    }

    #[must_use]
    pub fn item(mut self, id: impl Into<String>, label: impl Into<String>) -> Self {
        self.menu_items.push(TrayMenuItem {
            id: id.into(),
            label: label.into(),
            enabled: true,
        });
        self
    }
}

/// Severity tier for callout banners and notification center items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutSeverity {
    Info,
    Success,
    Warning,
    Error,
}

impl CalloutSeverity {
    #[must_use]
    pub fn color(self, theme: &ThemeTokens) -> Color {
        match self {
            Self::Info => theme.accent,
            Self::Success => theme.success(),
            Self::Warning => theme.warning(),
            Self::Error => theme.danger(),
        }
    }

    #[must_use]
    pub const fn icon_name(self) -> &'static str {
        match self {
            Self::Info => "bell",
            Self::Success => "sparkles",
            Self::Warning | Self::Error => "warning",
        }
    }
}

/// Persistent notification entry inside [`NotificationCenterState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEntry {
    pub id: u64,
    pub group: String,
    pub title: String,
    pub body: String,
    pub severity: CalloutSeverity,
    pub read: bool,
}

/// Grouped notification history & unread counter for an OS-style notification center.
#[derive(Debug, Clone, Default)]
pub struct NotificationCenterState {
    next_id: u64,
    entries: Vec<NotificationEntry>,
}

impl NotificationCenterState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(
        &mut self,
        group: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        severity: CalloutSeverity,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.entries.insert(
            0,
            NotificationEntry {
                id,
                group: group.into(),
                title: title.into(),
                body: body.into(),
                severity,
                read: false,
            },
        );
        id
    }

    pub fn mark_all_read(&mut self) {
        for e in &mut self.entries {
            e.read = true;
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.entries.retain(|e| e.id != id);
    }

    #[must_use]
    pub fn unread_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.read).count()
    }

    #[must_use]
    pub fn entries(&self) -> &[NotificationEntry] {
        &self.entries
    }
}

/// Declarative grouped notification center panel.
#[must_use]
pub fn notification_center(
    theme: &ThemeTokens,
    state: &NotificationCenterState,
    on_mark_all_read: impl Fn() + 'static,
) -> impl View {
    let mut list = vstack(8.0);
    if state.entries().is_empty() {
        list = list.push(txt!("All caught up — no notifications.").font_size(12.0).muted());
    } else {
        for entry in state.entries() {
            let accent = entry.severity.color(theme);
            list = list.push(
                container(
                    row![10.0;
                        dot(6.0).background(if entry.read { theme.border() } else { accent }),
                        col![2.0;
                            row![8.0;
                                txt!("{}", entry.title).font_size(13.0).semibold(),
                                txt!("{}", entry.group).font_size(10.5).muted(),
                            ]
                            .align_items(CrossAlign::Center),
                            txt!("{}", entry.body).font_size(11.5).muted(),
                        ]
                        .flex_grow(1.0),
                    ]
                    .align_items(CrossAlign::Center)
                    .fill_width(),
                )
                .pad_xy(12.0, 9.0)
                .rounded(theme.radius_sm())
                .background(with_alpha(theme.surface, 0.80))
                .border(1.0, theme.border())
                .fill_width(),
            );
        }
    }

    container(
        col![12.0;
            row![10.0;
                txt!("Notifications ({})", state.unread_count()).font_size(14.0).bold().flex_grow(1.0),
                button("Mark all read").style(ButtonStyle::Ghost).on_click(on_mark_all_read),
            ]
            .align_items(CrossAlign::Center)
            .fill_width(),
            divider(),
            list.fill_width(),
        ]
        .fill_width(),
    )
    .width(360.0)
    .pad(16.0)
    .rounded(theme.radius_lg())
    .background(theme.surface)
    .border(1.0, theme.border())
    .shadow(18.0, Color::rgba(0.0, 0.0, 0.0, 0.40))
}

/// Command entry inside a reusable [`CommandPaletteState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteCommand {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
}

/// Reusable `⌘K` Command Palette filter + keyboard selection state.
#[derive(Debug, Clone, Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub commands: Vec<PaletteCommand>,
}

impl CommandPaletteState {
    #[must_use]
    pub fn new(commands: Vec<PaletteCommand>) -> Self {
        Self {
            open: false,
            query: String::new(),
            selected: 0,
            commands,
        }
    }

    #[must_use]
    pub fn filtered(&self) -> Vec<&PaletteCommand> {
        let q = self.query.trim().to_ascii_lowercase();
        self.commands
            .iter()
            .filter(|c| q.is_empty() || c.label.to_ascii_lowercase().contains(&q))
            .collect()
    }

    pub fn move_selection(&mut self, delta: isize) {
        let count = self.filtered().len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        let next = (self.selected as isize + delta).rem_euclid(count as isize);
        self.selected = next as usize;
    }
}

/// Reusable `⌘K` command palette widget.
#[must_use]
pub fn command_palette(
    theme: &ThemeTokens,
    state: &CommandPaletteState,
    on_run: impl Fn(String) + Clone + 'static,
) -> impl View {
    let matches = state.filtered();
    let mut rows = vstack(4.0);
    if matches.is_empty() {
        rows = rows.push(txt!("No matching commands").font_size(12.5).muted());
    } else {
        for (i, cmd) in matches.iter().enumerate() {
            let active = i == state.selected;
            let cb = on_run.clone();
            let id = cmd.id.clone();
            let mut line = hstack(10.0)
                .push(txt!("{}", cmd.label).font_size(13.0).semibold().flex_grow(1.0));
            if let Some(sc) = &cmd.shortcut {
                line = line.push(
                    container(txt!("{}", sc).font_size(10.5).muted())
                        .pad_xy(6.0, 2.0)
                        .rounded(4.0)
                        .background(theme.background)
                        .border(1.0, theme.border()),
                );
            }
            rows = rows.push(
                container(line.align_items(CrossAlign::Center).fill_width())
                    .pad_xy(10.0, 8.0)
                    .rounded(theme.radius_sm())
                    .background(if active {
                        with_alpha(theme.accent, 0.20)
                    } else {
                        Color::rgba(0.0, 0.0, 0.0, 0.0)
                    })
                    .fill_width()
                    .on_click(move || cb(id.clone())),
            );
        }
    }

    let header = row![8.0;
        icon("search", 15.0),
        txt!("{}", if state.query.is_empty() { "Type a command..." } else { state.query.as_str() })
            .font_size(13.5)
            .color(if state.query.is_empty() { theme.muted_foreground() } else { theme.foreground })
            .flex_grow(1.0),
    ]
    .align_items(CrossAlign::Center)
    .fill_width();

    crate::ui_widgets::kit::command_palette_shell(theme, header, rows.fill_width())
}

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
    let frac = if max > 0.0 {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_color = if frac >= 0.85 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use astra_style_layout::Constraints;
    use astra_widgets::{CircularProgress, ProgressBar};

    fn viewport() -> Constraints {
        Constraints {
            max_width: 960.0,
            max_height: 640.0,
        }
    }

    #[test]
    fn indeterminate_progress_and_skeleton_animate_with_phase() {
        let theme = ThemeTokens::dark();
        let mut app_a = AstraApp::new(theme.clone(), StyleSheet::default());
        set_paint_animation_phase(0.1, false);
        app_a.mount_and_render(
            col![8.0;
                ProgressBar::indeterminate(),
                CircularProgress::indeterminate(),
                skeleton(120.0, 16.0),
            ],
            viewport(),
        );
        let cmds_a = app_a.display_list().commands.clone();

        let mut app_b = AstraApp::new(theme, StyleSheet::default());
        set_paint_animation_phase(0.65, false);
        app_b.mount_and_render(
            col![8.0;
                ProgressBar::indeterminate(),
                CircularProgress::indeterminate(),
                skeleton(120.0, 16.0),
            ],
            viewport(),
        );
        let cmds_b = app_b.display_list().commands.clone();
        set_paint_animation_phase(0.0, false);

        assert_ne!(cmds_a, cmds_b, "indeterminate controls and skeleton should animate across frames");
    }

    #[test]
    fn password_and_otp_pin_states_mask_and_collect_digits() {
        let mut pw = PasswordFieldState::new();
        pw.value = "hunter2".into();
        assert_eq!(pw.display_text(), "•••••••");
        pw.toggle_reveal();
        assert_eq!(pw.display_text(), "hunter2");

        let mut otp = OtpPinState::new(6, true);
        otp.push_str("12-34 5678");
        assert!(otp.is_complete());
        assert_eq!(otp.code(), "123456");
        otp.backspace();
        assert!(!otp.is_complete());
    }

    #[test]
    fn navigation_chrome_and_notification_center_work() {
        let mut nc = NotificationCenterState::new();
        let id = nc.push("Build", "Compiled", "0 warnings", CalloutSeverity::Success);
        nc.push("Runtime", "FEX ready", "HW TSO active", CalloutSeverity::Info);
        assert_eq!(nc.unread_count(), 2);
        nc.mark_all_read();
        assert_eq!(nc.unread_count(), 0);
        nc.dismiss(id);
        assert_eq!(nc.entries().len(), 1);

        let picker = FilePickerRequest::open_file("Select DLL").with_filter("DLL", &["dll"]);
        assert_eq!(picker.filters.len(), 1);
        let tray = SystemTrayConfig::new("play", "YAAGL").item("launch", "Launch");
        assert_eq!(tray.menu_items.len(), 1);
    }

    #[test]
    fn time_picker_combo_box_command_palette_and_views_mount() {
        let mut tp = TimePickerState::new(23, 55, true);
        tp.add_minutes(10);
        assert_eq!(tp.formatted(), "00:05");

        let mut cb = ComboBoxState::new(vec!["Rust".into(), "Metal".into(), "WGPU".into()], true);
        cb.query = "me".into();
        assert_eq!(cb.filtered_options(), vec!["Metal"]);
        cb.toggle("Metal");
        assert_eq!(cb.selected, vec!["Metal"]);

        let mut pal = CommandPaletteState::new(vec![
            PaletteCommand { id: "a".into(), label: "Open File".into(), shortcut: Some("⌘P".into()) },
            PaletteCommand { id: "b".into(), label: "Toggle Theme".into(), shortcut: None },
        ]);
        pal.move_selection(1);
        assert_eq!(pal.selected, 1);

        let theme = ThemeTokens::dark();
        let pw = PasswordFieldState::new();
        let otp = OtpPinState::new(4, false);
        let nc = NotificationCenterState::new();
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            col![10.0;
                password_field(&theme, &pw, "Password", || {}),
                otp_pin_field(&theme, &otp),
                breadcrumb(&theme, &["Home", "Settings", "DXMT"], |_| {}),
                pagination(&theme, 1, 5, |_| {}),
                stepper(&theme, &["Download", "Verify", "Launch"], 1),
                callout_banner(&theme, CalloutSeverity::Warning, "HUD On", "Metal HUD lowers FPS"),
                time_picker(&theme, tp, |_| {}, |_| {}),
                combo_box(&theme, &cb, |_| {}),
                meter_gauge(&theme, "VRAM", 24.0, 36.0, "GB"),
                notification_center(&theme, &nc, || {}),
                command_palette(&theme, &pal, |_| {}),
            ],
            viewport(),
        );
        assert!(!app.display_list().commands.is_empty());
    }
}
