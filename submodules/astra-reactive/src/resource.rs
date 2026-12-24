//! Reactive async resource with deterministic stale-token cancellation.

use crate::scheduler::AsyncResourceState;
use crate::scope::ReactiveRuntime;
use crate::signal::Signal;
use std::cell::Cell;
use std::rc::Rc;

/// Reactive handle tracking an asynchronous value (`Loading`, `Ready`, `Error`).
///
/// Each call to [`Self::begin_fetch`] issues a monotonically increasing token; calling
/// [`Self::resolve`] or [`Self::reject`] with an outdated token is ignored so slow
/// responses never overwrite newer requests.
#[derive(Clone)]
pub struct Resource<T: Clone + 'static> {
    state: Signal<AsyncResourceState<T>>,
    version: Rc<Cell<u64>>,
}

impl<T: Clone + 'static> Resource<T> {
    /// Creates a new resource starting in [`AsyncResourceState::Loading`].
    #[must_use]
    pub fn new(rt: &ReactiveRuntime) -> Self {
        Self {
            state: Signal::new(rt, AsyncResourceState::Loading),
            version: Rc::new(Cell::new(0)),
        }
    }

    /// Creates a new resource initialized with `value` in [`AsyncResourceState::Ready`].
    #[must_use]
    pub fn with_value(rt: &ReactiveRuntime, value: T) -> Self {
        Self {
            state: Signal::new(rt, AsyncResourceState::Ready(value)),
            version: Rc::new(Cell::new(0)),
        }
    }

    /// Advances the request version, marks the resource `Loading`, and returns the active token.
    pub fn begin_fetch(&self) -> u64 {
        let next = self.version.get().wrapping_add(1);
        self.version.set(next);
        self.state.set(AsyncResourceState::Loading);
        next
    }

    /// Commits `value` only if `token` matches the latest fetch. Returns `true` if applied.
    pub fn resolve(&self, token: u64, value: T) -> bool {
        if token != self.version.get() {
            return false;
        }
        self.state.set(AsyncResourceState::Ready(value));
        true
    }

    /// Commits `err` only if `token` matches the latest fetch. Returns `true` if applied.
    pub fn reject(&self, token: u64, err: impl Into<String>) -> bool {
        if token != self.version.get() {
            return false;
        }
        self.state.set(AsyncResourceState::Error(err.into()));
        true
    }

    /// Reads the current [`AsyncResourceState`] while tracking a reactive dependency.
    #[must_use]
    pub fn state(&self) -> AsyncResourceState<T> {
        self.state.get()
    }

    /// Returns the ready value, if available, while tracking a reactive dependency.
    #[must_use]
    pub fn get(&self) -> Option<T> {
        match self.state.get() {
            AsyncResourceState::Ready(v) => Some(v),
            _ => None,
        }
    }

    /// Returns `true` while a fetch is in flight, tracking a reactive dependency.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self.state.get(), AsyncResourceState::Loading)
    }

    /// Returns the current error message, if any, tracking a reactive dependency.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        match self.state.get() {
            AsyncResourceState::Error(msg) => Some(msg),
            _ => None,
        }
    }

    /// Returns the underlying reactive [`Signal`].
    #[must_use]
    pub fn signal(&self) -> Signal<AsyncResourceState<T>> {
        self.state.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memo::Effect;

    #[test]
    fn resource_rejects_stale_tokens_and_notifies_subscribers() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let res = Resource::<String>::new(&rt);
        assert!(res.is_loading());
        assert_eq!(res.get(), None);

        let seen = Rc::new(Cell::new(0));
        let seen_c = Rc::clone(&seen);
        let res_c = res.clone();
        let _eff = Effect::new(&rt, scope, move || {
            let _ = res_c.state();
            seen_c.set(seen_c.get() + 1);
        });
        assert_eq!(seen.get(), 1);

        let t1 = res.begin_fetch();
        let t2 = res.begin_fetch();
        assert!(!res.resolve(t1, "stale".into()));
        assert!(!res.reject(t1, "stale error"));
        assert!(res.is_loading());

        assert!(res.resolve(t2, "fresh".into()));
        assert_eq!(res.get().as_deref(), Some("fresh"));
        assert!(!res.is_loading());

        let t3 = res.begin_fetch();
        assert!(res.reject(t3, "network down"));
        assert_eq!(res.error().as_deref(), Some("network down"));
        assert!(seen.get() >= 4);

        let ready = Resource::with_value(&rt, 42);
        assert_eq!(ready.get(), Some(42));
    }
}
