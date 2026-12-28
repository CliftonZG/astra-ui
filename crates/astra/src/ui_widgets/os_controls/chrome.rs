use super::with_alpha;
use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};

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

