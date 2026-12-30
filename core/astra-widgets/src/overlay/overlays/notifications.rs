use super::*;

/// Visual severity for snackbars and toast messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ToastSeverity {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

/// Transient notification item managed by [`SnackbarHost`] or [`ToastQueue`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToastMessage {
    pub id: u64,
    pub text: String,
    pub action_label: Option<String>,
    pub remaining_ms: u32,
    pub severity: ToastSeverity,
}

/// FIFO queue for transient toast notifications.
#[derive(Debug, Clone, Default)]
pub struct ToastQueue {
    queue: VecDeque<ToastMessage>,
    next_id: u64,
}

impl ToastQueue {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn push(
        &mut self,
        text: impl Into<String>,
        severity: ToastSeverity,
        duration_ms: u32,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.queue.push_back(ToastMessage {
            id,
            text: text.into(),
            action_label: None,
            remaining_ms: duration_ms,
            severity,
        });
        id
    }
    pub fn push_with_action(
        &mut self,
        text: impl Into<String>,
        action_label: impl Into<String>,
        severity: ToastSeverity,
        duration_ms: u32,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.queue.push_back(ToastMessage {
            id,
            text: text.into(),
            action_label: Some(action_label.into()),
            remaining_ms: duration_ms,
            severity,
        });
        id
    }
    pub fn pop(&mut self) -> Option<ToastMessage> {
        self.queue.pop_front()
    }
    #[must_use]
    pub fn peek(&self) -> Option<&ToastMessage> {
        self.queue.front()
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
    pub fn clear(&mut self) {
        self.queue.clear();
    }
}

/// Single-slot snackbar host backed by a [`ToastQueue`].
#[derive(Debug, Clone, Default)]
pub struct SnackbarHost {
    pub current: Option<ToastMessage>,
    queue: ToastQueue,
}

impl SnackbarHost {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Shows immediately if idle, otherwise enqueues behind the active snackbar.
    pub fn show(
        &mut self,
        text: impl Into<String>,
        severity: ToastSeverity,
        duration_ms: u32,
    ) -> u64 {
        let id = self.queue.push(text, severity, duration_ms);
        if self.current.is_none() {
            self.current = self.queue.pop();
        }
        id
    }
    /// Dismisses the active snackbar and advances to the next queued item.
    pub fn dismiss_current(&mut self) -> Option<ToastMessage> {
        let dismissed = self.current.take();
        self.current = self.queue.pop();
        dismissed
    }
    /// Advances active snackbar lifetime by `elapsed_ms`, auto-dismissing when expired.
    pub fn tick(&mut self, elapsed_ms: u32) {
        if let Some(ref mut active) = self.current {
            active.remaining_ms = active.remaining_ms.saturating_sub(elapsed_ms);
            if active.remaining_ms == 0 {
                self.current = self.queue.pop();
            }
        }
    }
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.queue.len()
    }
    pub fn clear(&mut self) {
        self.current = None;
        self.queue.clear();
    }
}
