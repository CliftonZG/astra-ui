//! 3-pane Mail & Thread Reader (Apple Mail / Superhuman / Gmail).

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Standard mailbox folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MailboxKind {
    Inbox,
    Starred,
    Sent,
    Drafts,
    Archive,
    Trash,
}

impl MailboxKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Starred => "Starred",
            Self::Sent => "Sent",
            Self::Drafts => "Drafts",
            Self::Archive => "Archive",
            Self::Trash => "Trash",
        }
    }
}

/// One message inside an email thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailMessage {
    pub id: u64,
    pub sender: String,
    pub timestamp: String,
    pub body: String,
    pub attachments: Vec<String>,
}

/// A conversation thread displayed in the inbox list and reader pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailThread {
    pub id: u64,
    pub mailbox: MailboxKind,
    pub subject: String,
    pub snippet: String,
    pub unread: bool,
    pub starred: bool,
    pub labels: Vec<String>,
    pub messages: Vec<MailMessage>,
}

/// Stateful 3-pane mail client model.
#[derive(Debug, Clone)]
pub struct MailState {
    pub active_mailbox: MailboxKind,
    pub selected_thread: Option<u64>,
    pub search_query: String,
    pub threads: Vec<MailThread>,
}

impl MailState {
    #[must_use]
    pub fn new(threads: Vec<MailThread>) -> Self {
        let first = threads.first().map(|t| t.id);
        Self {
            active_mailbox: MailboxKind::Inbox,
            selected_thread: first,
            search_query: String::new(),
            threads,
        }
    }

    #[must_use]
    pub fn filtered_threads(&self) -> Vec<&MailThread> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.threads
            .iter()
            .filter(|t| match self.active_mailbox {
                MailboxKind::Starred => t.starred && t.mailbox != MailboxKind::Trash,
                other => t.mailbox == other,
            })
            .filter(|t| {
                q.is_empty()
                    || t.subject.to_ascii_lowercase().contains(&q)
                    || t.snippet.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }

    #[must_use]
    pub fn unread_count(&self, mailbox: MailboxKind) -> usize {
        self.threads
            .iter()
            .filter(|t| t.unread && t.mailbox == mailbox)
            .count()
    }

    pub fn toggle_star(&mut self, thread_id: u64) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.starred = !t.starred;
        }
    }

    pub fn mark_read(&mut self, thread_id: u64, unread: bool) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.unread = unread;
        }
    }

    pub fn archive_thread(&mut self, thread_id: u64) {
        if let Some(t) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            t.mailbox = MailboxKind::Archive;
            t.unread = false;
        }
    }

    #[must_use]
    pub fn selected_thread_ref(&self) -> Option<&MailThread> {
        let id = self.selected_thread?;
        self.threads.iter().find(|t| t.id == id)
    }
}

/// Renders the left mailbox navigation rail with unread counters.
#[must_use]
pub fn mail_sidebar_view(state: &MailState, theme: &ThemeTokens) -> impl View {
    let boxes = [
        MailboxKind::Inbox,
        MailboxKind::Starred,
        MailboxKind::Sent,
        MailboxKind::Drafts,
        MailboxKind::Archive,
        MailboxKind::Trash,
    ];
    let mut col = vstack(6.0).push(Text::new("Mailboxes").font_size(13.0));
    for mb in boxes {
        let unread = state.unread_count(mb);
        let label = if unread > 0 {
            format!("{} ({unread})", mb.label())
        } else {
            mb.label().to_string()
        };
        let bg = if state.active_mailbox == mb {
            theme.accent
        } else {
            theme.background
        };
        col = col.push(
            container(Text::new(label).font_size(12.0))
                .pad(7.0)
                .rounded(6.0)
                .background(bg),
        );
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders the middle thread list pane.
#[must_use]
pub fn mail_thread_list_view(state: &MailState, theme: &ThemeTokens) -> impl View {
    let list = state.filtered_threads();
    let mut col = vstack(6.0).push(
        Text::new(format!("{} ({})", state.active_mailbox.label(), list.len())).font_size(13.0),
    );
    if list.is_empty() {
        col = col.push(Text::new("No messages in this mailbox").font_size(11.5));
    }
    for t in list {
        let active = state.selected_thread == Some(t.id);
        let bg = if active {
            Color::rgba(0.20, 0.34, 0.56, 0.65)
        } else {
            theme.background
        };
        let prefix = match (t.unread, t.starred) {
            (true, true) => "● ★ ",
            (true, false) => "● ",
            (false, true) => "★ ",
            (false, false) => "",
        };
        col = col.push(
            container(
                vstack(3.0)
                    .push(Text::new(format!("{prefix}{}", t.subject)).font_size(12.5))
                    .push(Text::new(&t.snippet).font_size(11.0)),
            )
            .pad(8.0)
            .rounded(6.0)
            .background(bg),
        );
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders the right-hand thread conversation reader pane.
#[must_use]
pub fn mail_reader_view(state: &MailState, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(10.0);
    if let Some(t) = state.selected_thread_ref() {
        col = col.push(Text::new(&t.subject).font_size(15.0));
        if !t.labels.is_empty() {
            let mut tags = hstack(6.0);
            for l in &t.labels {
                tags = tags.push(
                    container(Text::new(l).font_size(10.5))
                        .pad(4.0)
                        .rounded(4.0)
                        .background(theme.background),
                );
            }
            col = col.push(tags);
        }
        for m in &t.messages {
            let mut msg_col = vstack(4.0)
                .push(
                    hstack(12.0)
                        .push(Text::new(&m.sender).font_size(12.5))
                        .push(Text::new(&m.timestamp).font_size(11.0)),
                )
                .push(Text::new(&m.body).font_size(12.0));
            if !m.attachments.is_empty() {
                msg_col = msg_col.push(
                    Text::new(format!("Attachments: {}", m.attachments.join(", "))).font_size(11.0),
                );
            }
            col = col.push(
                container(msg_col)
                    .pad(10.0)
                    .rounded(8.0)
                    .background(theme.background),
            );
        }
    } else {
        col = col.push(Text::new("Select a thread to read").font_size(12.5));
    }
    container(col).pad(12.0).rounded(8.0).background(theme.surface)
}
