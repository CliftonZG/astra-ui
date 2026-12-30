//! Batching, transactions, and async resource lifecycle state.

use crate::scope::ReactiveRuntime;

/// Runs `f` while coalescing subscriber notifications until the outermost batch completes.
pub fn batch<R>(runtime: &ReactiveRuntime, f: impl FnOnce() -> R) -> R {
    runtime.enter_batch();
    let _restore = crate::scope::on_drop(|| runtime.exit_batch());
    f()
}

/// Alias for [`batch`] emphasizing atomic multi-signal state transitions.
pub fn transaction<R>(runtime: &ReactiveRuntime, f: impl FnOnce() -> R) -> R {
    batch(runtime, f)
}

/// Executes `f` without subscribing the enclosing computation to any signal reads inside `f`.
pub fn untracked<R>(runtime: &ReactiveRuntime, f: impl FnOnce() -> R) -> R {
    runtime.untracked(f)
}

/// Explicit state machine for background async resources feeding reactive UI views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AsyncResourceState<T> {
    Idle,
    Loading,
    Ready(T),
    Error(String),
}

impl<T> AsyncResourceState<T> {
    /// Returns `true` while a fetch or background computation is in flight.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Borrows the resolved value if ready.
    #[must_use]
    pub fn as_ready(&self) -> Option<&T> {
        match self {
            Self::Ready(v) => Some(v),
            _ => None,
        }
    }
}
