//! Panic-isolating error boundary widget and callback/paint fault fencing.
//!
//! Catches unwinding panics during [`View::into_node`], event callbacks, and custom
//! painting so a single misbehaving pane or plugin quarantines into a recoverable
//! fallback view instead of crashing the entire application.

use astra_widgets::{View, ViewNode};
use std::any::Any;
use std::cell::RefCell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

/// Extracts a human-readable message from a caught panic payload.
#[must_use]
pub fn panic_payload_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unexpected widget panic".to_string()
    }
}

/// Metadata recorded when a guarded pane build, paint, or event callback panics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultInfo {
    /// Component, pane, or handler label where the panic originated.
    pub source: String,
    /// Human-readable panic payload message.
    pub message: String,
    /// Total panics caught by this boundary since the last reset.
    pub count: u32,
}

/// Shared per-pane fault state that fences build, paint, and event callbacks.
///
/// Cloneable handle (`Rc`-backed on the UI thread, zero `Mutex` poisoning).
/// Pair with [`ErrorBoundary::with_state`] and call [`Self::reset`] from a
/// "Reload Pane" button to recover without losing work in sibling panes.
#[derive(Debug, Clone, Default)]
pub struct FaultBoundaryState {
    inner: Rc<RefCell<Option<FaultInfo>>>,
}

impl FaultBoundaryState {
    /// Creates a healthy (unfaulted) boundary state handle.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the recorded fault if this boundary is currently quarantined.
    #[must_use]
    pub fn fault(&self) -> Option<FaultInfo> {
        self.inner.borrow().clone()
    }

    /// Returns `true` if a build, paint, or callback panic has quarantined this boundary.
    #[must_use]
    pub fn is_faulted(&self) -> bool {
        self.inner.borrow().is_some()
    }

    /// Clears the quarantined fault so the next frame attempts to rebuild the pane.
    pub fn reset(&self) {
        *self.inner.borrow_mut() = None;
    }

    /// Records a fault message directly (e.g. from an external worker crash or caught panic).
    pub fn record_fault(&self, source: impl Into<String>, message: impl Into<String>) {
        let mut slot = self.inner.borrow_mut();
        let next_count = slot.as_ref().map_or(1, |f| f.count.saturating_add(1));
        *slot = Some(FaultInfo {
            source: source.into(),
            message: message.into(),
            count: next_count,
        });
    }

    /// Executes `f` inside `catch_unwind`, quarantining this boundary on panic instead of crashing.
    pub fn guard<R>(&self, source: &str, f: impl FnOnce() -> R) -> Option<R> {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(val) => Some(val),
            Err(payload) => {
                self.record_fault(source, panic_payload_message(&*payload));
                None
            }
        }
    }

    /// Wraps a zero-argument event callback (such as `button().on_click(...)`) in a panic fence.
    ///
    /// If the callback panics, the panic is caught, recorded into this [`FaultBoundaryState`],
    /// and the UI event loop continues running uninterrupted.
    pub fn guard_callback(
        &self,
        source: impl Into<String>,
        mut callback: impl FnMut() + 'static,
    ) -> impl FnMut() + 'static {
        let state = self.clone();
        let src = source.into();
        move || {
            let _ = state.guard(&src, &mut callback);
        }
    }
}

/// Wraps a subtree builder and catches unwinding panics, rendering a fallback view instead.
pub struct ErrorBoundary<B, F> {
    state: Option<FaultBoundaryState>,
    source: String,
    build: B,
    fallback: F,
}

impl<B, F, V, FV> ErrorBoundary<B, F>
where
    B: FnOnce() -> V,
    F: FnOnce(String) -> FV,
    V: View,
    FV: View,
{
    /// Creates a stateless panic-isolating error boundary around `build`.
    #[must_use]
    pub fn new(build: B, fallback: F) -> Self {
        Self {
            state: None,
            source: "view".into(),
            build,
            fallback,
        }
    }

    /// Creates a stateful error boundary wired to a [`FaultBoundaryState`].
    ///
    /// If `state` was already faulted by a guarded event callback or paint closure,
    /// `build` is skipped and `fallback` renders immediately until `state.reset()` is called.
    #[must_use]
    pub fn with_state(
        state: FaultBoundaryState,
        source: impl Into<String>,
        build: B,
        fallback: F,
    ) -> Self {
        Self {
            state: Some(state),
            source: source.into(),
            build,
            fallback,
        }
    }
}

impl<B, F, V, FV> View for ErrorBoundary<B, F>
where
    B: FnOnce() -> V,
    F: FnOnce(String) -> FV,
    V: View,
    FV: View,
{
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        if let Some(ref st) = self.state {
            if let Some(fault) = st.fault() {
                return (self.fallback)(format!("{}: {}", fault.source, fault.message))
                    .into_node(next_id);
            }
        }
        let saved_id = *next_id;
        match catch_unwind(AssertUnwindSafe(|| (self.build)().into_node(next_id))) {
            Ok(node) => node,
            Err(payload) => {
                *next_id = saved_id;
                let msg = panic_payload_message(&*payload);
                if let Some(ref st) = self.state {
                    st.record_fault(self.source, msg.clone());
                }
                (self.fallback)(msg).into_node(next_id)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::Text;

    #[test]
    fn error_boundary_renders_normal_view_when_ok() {
        let mut next_id = 1;
        let node = ErrorBoundary::new(
            || Text::new("healthy"),
            |err| Text::new(format!("error: {err}")),
        )
        .into_node(&mut next_id);
        assert_eq!(node.label.as_deref(), Some("healthy"));
    }

    #[test]
    fn error_boundary_catches_panic_and_renders_fallback() {
        let mut next_id = 1;
        let node = ErrorBoundary::new(
            || -> Text { panic!("boom in widget") },
            |err| Text::new(format!("recovered: {err}")),
        )
        .into_node(&mut next_id);
        assert_eq!(node.label.as_deref(), Some("recovered: boom in widget"));
        assert_eq!(
            node.id,
            astra_widgets::ViewId(1),
            "next_id must roll back cleanly on panic"
        );
    }

    #[test]
    fn fault_boundary_fences_callbacks_and_supports_reload() {
        let state = FaultBoundaryState::new();
        let mut cb = state.guard_callback("decompiler_click", || {
            panic!("corrupted symbol table");
        });
        cb();

        assert!(state.is_faulted());
        let mut next_id = 1;
        let quarantined = ErrorBoundary::with_state(
            state.clone(),
            "decompiler",
            || Text::new("should be skipped while faulted"),
            |err| Text::new(format!("quarantined: {err}")),
        )
        .into_node(&mut next_id);
        assert_eq!(
            quarantined.label.as_deref(),
            Some("quarantined: decompiler_click: corrupted symbol table")
        );

        // Reloading the pane clears the fault and restores normal rendering.
        state.reset();
        assert!(!state.is_faulted());
        let recovered = ErrorBoundary::with_state(
            state,
            "decompiler",
            || Text::new("decompiler online"),
            |err| Text::new(err),
        )
        .into_node(&mut next_id);
        assert_eq!(recovered.label.as_deref(), Some("decompiler online"));
    }
}
