#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired state, focus, and view-lifecycle primitives:
//!
//! - [`FocusState`] (`@FocusState`): reactive enum/key-based focus tracking with [`FocusState::bind_field`].
//! - [`TaskLifecycle`] (`.task(id:)`): declarative view-scoped task start/cancel/restart controller.
//! - [`ChangeObserver`] (`.onChange(of:)`): declarative change detector without manual previous-value boilerplate.
//! - [`StorageBackend`], [`MemoryStorage`], [`FileKeyValueStorage`], [`AppStorage`] (`@AppStorage`),
//!   and [`SceneStorage`] (`@SceneStorage`): reactive `Signal<T>` persistence primitives.
//!
//! All APIs are pure safe Rust (`#![forbid(unsafe_code)]`) and strictly opt-in with zero breaking
//! changes to existing Astra widgets or runtime APIs.

mod storage;
pub use storage::*;


use std::fmt;

use astra_reactive::{ReactiveRuntime, Signal};
use astra_widgets::{View, ViewExt};

// ---------------------------------------------------------------------------
// FocusState (@FocusState)
// ---------------------------------------------------------------------------

/// Reactive focus handle modeled after SwiftUI's `@FocusState`.
///
/// Tracks an optional focused field `F` inside an [`astra_reactive::Signal<Option<F>>`] so
/// views and reactive effects re-evaluate automatically when focus moves or clears.
pub struct FocusState<F: Clone + PartialEq + 'static> {
    signal: Signal<Option<F>>,
}

impl<F: Clone + PartialEq + 'static> Clone for FocusState<F> {
    fn clone(&self) -> Self {
        Self {
            signal: self.signal.clone(),
        }
    }
}

impl<F: Clone + PartialEq + 'static> Default for FocusState<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: Clone + PartialEq + fmt::Debug + 'static> fmt::Debug for FocusState<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FocusState")
            .field("focused", &self.signal.get())
            .finish()
    }
}

impl<F: Clone + PartialEq + 'static> FocusState<F> {
    /// Creates a new unfocused [`FocusState`] backed by an isolated [`ReactiveRuntime`].
    #[must_use]
    pub fn new() -> Self {
        let runtime = ReactiveRuntime::new();
        Self::with_runtime(&runtime)
    }

    /// Creates a new unfocused [`FocusState`] attached to `runtime` so effects and memos
    /// in that runtime subscribe to focus changes.
    #[must_use]
    pub fn with_runtime(runtime: &ReactiveRuntime) -> Self {
        Self {
            signal: Signal::new(runtime, None),
        }
    }

    /// Wraps an existing `Signal<Option<F>>` as a [`FocusState`].
    #[must_use]
    pub fn from_signal(signal: Signal<Option<F>>) -> Self {
        Self { signal }
    }

    /// Returns the underlying reactive [`Signal<Option<F>>`].
    #[must_use]
    pub fn signal(&self) -> &Signal<Option<F>> {
        &self.signal
    }

    /// Returns the currently focused field, or `None` if nothing is focused.
    #[must_use]
    pub fn focused(&self) -> Option<F> {
        self.signal.get()
    }

    /// Returns `true` if `field` is currently focused.
    #[must_use]
    pub fn is_focused(&self, field: &F) -> bool {
        self.signal.with(|current| current.as_ref() == Some(field))
    }

    /// Moves focus to `field`, notifying subscribers only if focus actually changed.
    pub fn focus(&self, field: F) {
        self.signal.set_if_changed(Some(field));
    }

    /// Clears focus (`None`), notifying subscribers only if a field was previously focused.
    pub fn clear(&self) {
        self.signal.set_if_changed(None);
    }

    /// Binds `view` to `field`: reflects focus via `.selected(is_focused)` and activates
    /// focus for `field` when clicked/activated.
    #[track_caller]
    #[must_use]
    pub fn bind_field(&self, field: F, view: impl View) -> impl View {
        let focused = self.is_focused(&field);
        let state = self.clone();
        view.selected(focused)
            .on_click(move || state.focus(field.clone()))
    }
}

// ---------------------------------------------------------------------------
// TaskLifecycle (.task(id:))
// ---------------------------------------------------------------------------

/// Declarative view-scoped task lifecycle controller modeled after SwiftUI's `.task(id:)`.
///
/// Tracks the active task identifier so:
/// - First appearance starts the task without invoking `on_cancel`.
/// - Re-renders with an unchanged `id` are no-ops.
/// - Re-renders with a new `id` cancel the previous task before starting the new one.
/// - View disappearance cancels the active task (and is a no-op if already inactive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLifecycle<Id: Clone + PartialEq> {
    active_id: Option<Id>,
}

impl<Id: Clone + PartialEq> Default for TaskLifecycle<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id: Clone + PartialEq> TaskLifecycle<Id> {
    /// Creates an idle [`TaskLifecycle`] with no active task.
    #[must_use]
    pub fn new() -> Self {
        Self { active_id: None }
    }

    /// Synchronizes the lifecycle with the view's current `id`.
    ///
    /// Returns `true` if a task was started (first appear or `id` changed), or `false` if
    /// the same `id` was already active.
    pub fn on_appear_or_id_change(
        &mut self,
        id: Id,
        on_cancel: impl FnOnce(),
        on_start: impl FnOnce(&Id),
    ) -> bool {
        if self.active_id.as_ref() == Some(&id) {
            return false;
        }
        if self.active_id.is_some() {
            on_cancel();
        }
        self.active_id = Some(id);
        if let Some(current) = self.active_id.as_ref() {
            on_start(current);
        }
        true
    }

    /// Cancels the active task (if any) when the view disappears.
    ///
    /// Returns `true` if an active task was cancelled, or `false` if already idle.
    pub fn on_disappear(&mut self, on_cancel: impl FnOnce()) -> bool {
        if self.active_id.take().is_some() {
            on_cancel();
            true
        } else {
            false
        }
    }

    /// Returns `true` while a task is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active_id.is_some()
    }

    /// Returns a reference to the active task identifier, if any.
    #[must_use]
    pub fn current_id(&self) -> Option<&Id> {
        self.active_id.as_ref()
    }
}

// ---------------------------------------------------------------------------
// ChangeObserver (.onChange(of:))
// ---------------------------------------------------------------------------

/// Declarative change observer modeled after SwiftUI's `.onChange(of:)`.
///
/// Eliminates manual `prev_value` tracking by invoking `on_change(&old, &new)` only when
/// `next` differs from the previously observed value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeObserver<T: Clone + PartialEq> {
    previous: Option<T>,
}

impl<T: Clone + PartialEq> Default for ChangeObserver<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + PartialEq> ChangeObserver<T> {
    /// Creates an uninitialized observer. The first [`Self::check`] records the baseline
    /// without firing `on_change`.
    #[must_use]
    pub fn new() -> Self {
        Self { previous: None }
    }

    /// Creates an observer seeded with an `initial` baseline so the first divergent
    /// [`Self::check`] fires `on_change(&initial, &next)`.
    #[must_use]
    pub fn with_initial(initial: T) -> Self {
        Self {
            previous: Some(initial),
        }
    }

    /// Observes `next`, calling `on_change(&old, &next)` and returning `true` only when a
    /// previous value existed and differed from `next`.
    pub fn check(&mut self, next: T, on_change: impl FnOnce(&T, &T)) -> bool {
        match &self.previous {
            None => {
                self.previous = Some(next);
                false
            }
            Some(prev) if prev == &next => false,
            Some(prev) => {
                on_change(prev, &next);
                self.previous = Some(next);
                true
            }
        }
    }

    /// Returns the most recently observed value, if any.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.previous.as_ref()
    }

    /// Clears the recorded baseline so the next [`Self::check`] establishes a fresh one.
    pub fn reset(&mut self) {
        self.previous = None;
    }
}

// ---------------------------------------------------------------------------
// StorageBackend + MemoryStorage + FileKeyValueStorage
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
