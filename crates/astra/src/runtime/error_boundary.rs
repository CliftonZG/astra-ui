//! Panic-isolating error boundary widget, inspired by Dioxus's `ErrorBoundary`.
//!
//! Catches unwinding panics inside a subtree builder during [`View::into_node`] and renders
//! a fallback view instead of crashing the entire native GUI window.

use astra_widgets::{View, ViewNode};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Wraps a subtree builder and catches unwinding panics, rendering a fallback view instead.
pub struct ErrorBoundary<B, F> {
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
    /// Creates a new panic-isolating error boundary around `build`.
    #[must_use]
    pub fn new(build: B, fallback: F) -> Self {
        Self { build, fallback }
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
        let saved_id = *next_id;
        match catch_unwind(AssertUnwindSafe(|| (self.build)().into_node(next_id))) {
            Ok(node) => node,
            Err(payload) => {
                *next_id = saved_id;
                let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                    (*s).to_string()
                } else if let Some(s) = payload.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unexpected widget panic".to_string()
                };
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
}
