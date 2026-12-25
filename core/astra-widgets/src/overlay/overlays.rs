//! Modal overlays, sheets, popovers, tooltips, context menus, and toast/snackbar queues.

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

fn leaf_node(
    next_id: &mut u64,
    kind: &str,
    label: Option<String>,
    modifiers: ViewModifier,
) -> ViewNode {
    let id = ViewId(*next_id);
    *next_id += 1;
    ViewNode {
        id,
        kind: kind.into(),
        label: label.map(Into::into),
        spacing: 0.0,
        modifiers,
        children: Vec::new(),
    }
}

/// Anchor placement relative to a target widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OverlayPlacement {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

/// Modal dialog container with optional action labels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dialog {
    pub title: String,
    pub body: Option<String>,
    pub open: bool,
    pub dismissible: bool,
    pub confirm_label: Option<String>,
    pub cancel_label: Option<String>,
    pub modifiers: ViewModifier,
}

impl Dialog {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: None,
            open: false,
            dismissible: true,
            confirm_label: None,
            cancel_label: None,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }
    #[must_use]
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }
    #[must_use]
    pub fn confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = Some(label.into());
        self
    }
    #[must_use]
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = Some(label.into());
        self
    }
    pub fn open(&mut self) {
        self.open = true;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    /// Dismisses the dialog only if `dismissible` is true.
    pub fn dismiss(&mut self) -> bool {
        if self.dismissible && self.open {
            self.open = false;
            true
        } else {
            false
        }
    }
}

impl View for Dialog {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "Dialog", Some(self.title), self.modifiers)
    }
}

/// High-emphasis confirmation or warning alert dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertDialog {
    pub title: String,
    pub message: String,
    pub open: bool,
    pub destructive: bool,
    pub confirm_label: String,
    pub cancel_label: String,
    pub modifiers: ViewModifier,
}

impl AlertDialog {
    #[must_use]
    pub fn new(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            open: false,
            destructive: false,
            confirm_label: "OK".into(),
            cancel_label: "Cancel".into(),
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }
    #[must_use]
    pub fn actions(mut self, confirm: impl Into<String>, cancel: impl Into<String>) -> Self {
        self.confirm_label = confirm.into();
        self.cancel_label = cancel.into();
        self
    }
    pub fn open(&mut self) {
        self.open = true;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
}

impl View for AlertDialog {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "AlertDialog", Some(self.title), self.modifiers)
    }
}

/// Snap detent for a [`ModalBottomSheet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SheetDetent {
    Collapsed,
    #[default]
    Half,
    Expanded,
}

/// Bottom sheet modal overlay supporting snap detents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModalBottomSheet {
    pub title: Option<String>,
    pub open: bool,
    pub detent: SheetDetent,
    pub dismissible: bool,
    pub modifiers: ViewModifier,
}

impl ModalBottomSheet {
    #[must_use]
    pub fn new() -> Self {
        Self {
            title: None,
            open: false,
            detent: SheetDetent::Half,
            dismissible: true,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
    pub fn open(&mut self, detent: SheetDetent) {
        self.detent = detent;
        self.open = true;
    }
    pub fn set_detent(&mut self, detent: SheetDetent) {
        self.detent = detent;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    pub fn dismiss(&mut self) -> bool {
        if self.dismissible && self.open {
            self.open = false;
            true
        } else {
            false
        }
    }
}

impl Default for ModalBottomSheet {
    fn default() -> Self {
        Self::new()
    }
}
impl View for ModalBottomSheet {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "ModalBottomSheet", self.title, self.modifiers)
    }
}

/// Anchored popover surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Popover {
    pub anchor_id: String,
    pub placement: OverlayPlacement,
    pub content: String,
    pub open: bool,
    pub modifiers: ViewModifier,
}

impl Popover {
    #[must_use]
    pub fn new(anchor_id: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            anchor_id: anchor_id.into(),
            placement: OverlayPlacement::Bottom,
            content: content.into(),
            open: false,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }
    pub fn open(&mut self) {
        self.open = true;
    }
    pub fn close(&mut self) {
        self.open = false;
    }
    pub fn toggle(&mut self) -> bool {
        self.open = !self.open;
        self.open
    }
}

impl View for Popover {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "Popover", Some(self.content), self.modifiers)
    }
}

/// Transient hover/focus tooltip descriptor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tooltip {
    pub text: String,
    pub placement: OverlayPlacement,
    pub delay_ms: u32,
    pub visible: bool,
    pub modifiers: ViewModifier,
}

impl Tooltip {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            placement: OverlayPlacement::Top,
            delay_ms: 400,
            visible: false,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }
    #[must_use]
    pub fn delay_ms(mut self, delay_ms: u32) -> Self {
        self.delay_ms = delay_ms;
        self
    }
    pub fn show(&mut self) {
        self.visible = true;
    }
    pub fn hide(&mut self) {
        self.visible = false;
    }
}

impl View for Tooltip {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(next_id, "Tooltip", Some(self.text), self.modifiers)
    }
}

/// Single entry inside a [`ContextMenu`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItem {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
    pub enabled: bool,
    pub destructive: bool,
    pub separator_before: bool,
}

impl MenuItem {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: None,
            enabled: true,
            destructive: false,
            separator_before: false,
        }
    }
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    #[must_use]
    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }
    #[must_use]
    pub fn separator_before(mut self, sep: bool) -> Self {
        self.separator_before = sep;
        self
    }
}

/// Context menu state with keyboard highlight navigation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextMenu {
    pub items: Vec<MenuItem>,
    pub open: bool,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub highlighted_index: Option<usize>,
    pub modifiers: ViewModifier,
}

impl ContextMenu {
    #[must_use]
    pub fn new(items: Vec<MenuItem>) -> Self {
        Self {
            items,
            open: false,
            anchor_x: 0.0,
            anchor_y: 0.0,
            highlighted_index: None,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn open_at(&mut self, x: f32, y: f32) {
        self.anchor_x = x;
        self.anchor_y = y;
        self.open = true;
        self.highlighted_index = self.items.iter().position(|item| item.enabled);
    }
    pub fn close(&mut self) {
        self.open = false;
        self.highlighted_index = None;
    }
    /// Moves highlight forward to the next enabled item, wrapping around.
    pub fn highlight_next(&mut self) {
        let len = self.items.len();
        if len == 0 {
            return;
        }
        let start = self.highlighted_index.map_or(0, |i| (i + 1) % len);
        for offset in 0..len {
            let idx = (start + offset) % len;
            if self.items[idx].enabled {
                self.highlighted_index = Some(idx);
                return;
            }
        }
    }
    /// Moves highlight backward to the previous enabled item, wrapping around.
    pub fn highlight_prev(&mut self) {
        let len = self.items.len();
        if len == 0 {
            return;
        }
        let start = self
            .highlighted_index
            .map_or(len - 1, |i| (i + len - 1) % len);
        for offset in 0..len {
            let idx = (start + len - offset) % len;
            if self.items[idx].enabled {
                self.highlighted_index = Some(idx);
                return;
            }
        }
    }
    /// Activates the currently highlighted menu item and closes the menu.
    pub fn select_highlighted(&mut self) -> Option<&str> {
        let idx = self.highlighted_index?;
        if !self.items.get(idx).is_some_and(|i| i.enabled) {
            return None;
        }
        self.open = false;
        self.highlighted_index = None;
        Some(self.items[idx].id.as_str())
    }
}

impl View for ContextMenu {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        leaf_node(
            next_id,
            "ContextMenu",
            Some(format!("{} items", self.items.len())),
            self.modifiers,
        )
    }
}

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
