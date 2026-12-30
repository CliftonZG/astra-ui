//! Scoped ownership and deterministic disposal for the reactive graph.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// Unique identifier for a reactive ownership scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(pub u64);

/// Unique identifier for a reactive computation (memo or effect).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComputationId(pub u64);

/// Unique identifier for a reactive signal source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SignalId(pub u64);

type CleanupFn = Box<dyn FnOnce()>;
type NotifyFn = Rc<dyn Fn()>;

// Derived values settle before observers run. IDs make tie-breaking deterministic.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Phase {
    Derive,
    Effect,
}

pub(crate) struct OnDrop<F: FnOnce()>(Option<F>);

pub(crate) fn on_drop<F: FnOnce()>(restore: F) -> OnDrop<F> {
    OnDrop(Some(restore))
}

impl<F: FnOnce()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        if let Some(restore) = self.0.take() {
            restore();
        }
    }
}

#[derive(Default)]
struct ScopeRecord {
    parent: Option<ScopeId>,
    children: Vec<ScopeId>,
    cleanups: Vec<CleanupFn>,
    computations: Vec<ComputationId>,
    contexts: HashMap<TypeId, Rc<dyn Any>>,
}

#[derive(Default)]
struct Inner {
    next_scope_id: u64,
    next_signal_id: u64,
    next_computation_id: u64,
    scopes: HashMap<ScopeId, ScopeRecord>,
    observer_stack: Vec<ComputationId>,
    signal_subscribers: HashMap<SignalId, HashSet<ComputationId>>,
    computation_sources: HashMap<ComputationId, HashSet<SignalId>>,
    computation_notifiers: HashMap<ComputationId, (Phase, NotifyFn)>,
    batch_depth: usize,
    pending: BTreeSet<(Phase, ComputationId)>,
    flushing: bool,
}

/// Shared handle to a single-threaded reactive runtime graph.
#[derive(Clone, Default)]
pub struct ReactiveRuntime {
    inner: Rc<RefCell<Inner>>,
}

impl ReactiveRuntime {
    /// Creates a new isolated reactive runtime.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a root or child ownership scope.
    #[must_use]
    pub fn create_scope(&self, parent: Option<ScopeId>) -> ScopeId {
        let mut inner = self.inner.borrow_mut();
        inner.next_scope_id += 1;
        let id = ScopeId(inner.next_scope_id);
        inner.scopes.insert(
            id,
            ScopeRecord {
                parent,
                ..ScopeRecord::default()
            },
        );
        if let Some(parent_id) = parent {
            if let Some(p) = inner.scopes.get_mut(&parent_id) {
                p.children.push(id);
            }
        }
        id
    }

    /// Returns `true` if `scope` exists and has not been disposed.
    #[must_use]
    pub fn is_scope_alive(&self, scope: ScopeId) -> bool {
        self.inner.borrow().scopes.contains_key(&scope)
    }

    /// Registers a deterministic cleanup callback bound to `scope`.
    pub fn on_cleanup(&self, scope: ScopeId, cleanup: impl FnOnce() + 'static) {
        let mut inner = self.inner.borrow_mut();
        if let Some(record) = inner.scopes.get_mut(&scope) {
            record.cleanups.push(Box::new(cleanup));
        }
    }

    /// Provides a typed context value on `scope`, visible to all descendant scopes.
    pub fn provide_context<T: 'static>(&self, scope: ScopeId, value: T) {
        let mut inner = self.inner.borrow_mut();
        if let Some(record) = inner.scopes.get_mut(&scope) {
            record.contexts.insert(TypeId::of::<T>(), Rc::new(value));
        }
    }

    /// Looks up a typed context value walking from `scope` up through its ancestors.
    #[must_use]
    pub fn use_context<T: 'static>(&self, scope: ScopeId) -> Option<Rc<T>> {
        let inner = self.inner.borrow();
        let mut current = Some(scope);
        while let Some(id) = current {
            let record = inner.scopes.get(&id)?;
            if let Some(val) = record.contexts.get(&TypeId::of::<T>()) {
                return Rc::clone(val).downcast::<T>().ok();
            }
            current = record.parent;
        }
        None
    }

    /// Disposes `scope`, all descendant scopes, their computations, and runs cleanups in LIFO order.
    pub fn dispose_scope(&self, scope: ScopeId) {
        let record = {
            let mut inner = self.inner.borrow_mut();
            let Some(record) = inner.scopes.remove(&scope) else {
                return;
            };
            if let Some(parent) = record.parent.and_then(|id| inner.scopes.get_mut(&id)) {
                parent.children.retain(|id| *id != scope);
            }
            record
        };

        for child in record.children {
            self.dispose_scope(child);
        }
        for comp in record.computations {
            self.detach_computation(comp);
        }
        for cleanup in record.cleanups.into_iter().rev() {
            cleanup();
        }
    }

    pub(crate) fn alloc_signal_id(&self) -> SignalId {
        let mut inner = self.inner.borrow_mut();
        inner.next_signal_id += 1;
        SignalId(inner.next_signal_id)
    }

    pub(crate) fn alloc_computation(
        &self,
        scope: ScopeId,
        phase: Phase,
        notifier: NotifyFn,
    ) -> ComputationId {
        let mut inner = self.inner.borrow_mut();
        inner.next_computation_id += 1;
        let id = ComputationId(inner.next_computation_id);
        if let Some(record) = inner.scopes.get_mut(&scope) {
            record.computations.push(id);
            inner.computation_notifiers.insert(id, (phase, notifier));
        }
        id
    }

    pub(crate) fn track_read(&self, signal_id: SignalId) {
        let mut inner = self.inner.borrow_mut();
        if let Some(&observer) = inner.observer_stack.last() {
            inner
                .signal_subscribers
                .entry(signal_id)
                .or_default()
                .insert(observer);
            inner
                .computation_sources
                .entry(observer)
                .or_default()
                .insert(signal_id);
        }
    }

    pub(crate) fn run_tracked<R>(&self, comp: ComputationId, f: impl FnOnce() -> R) -> R {
        self.clear_sources(comp);
        self.inner.borrow_mut().observer_stack.push(comp);
        let _restore = on_drop(|| {
            self.inner.borrow_mut().observer_stack.pop();
        });
        f()
    }

    /// Executes `f` without recording any reactive dependencies in the enclosing computation.
    pub fn untracked<R>(&self, f: impl FnOnce() -> R) -> R {
        let saved = std::mem::take(&mut self.inner.borrow_mut().observer_stack);
        let _restore = on_drop(|| self.inner.borrow_mut().observer_stack = saved);
        f()
    }

    pub(crate) fn notify_signal(&self, signal_id: SignalId) {
        {
            let mut inner = self.inner.borrow_mut();
            let Inner {
                signal_subscribers,
                computation_notifiers,
                observer_stack,
                pending,
                ..
            } = &mut *inner;
            let Some(subs) = signal_subscribers.get(&signal_id) else {
                return;
            };
            for id in subs {
                if observer_stack.contains(id) {
                    continue;
                }
                if let Some((phase, _)) = computation_notifiers.get(id) {
                    pending.insert((*phase, *id));
                }
            }
        }
        self.flush();
    }

    pub(crate) fn enter_batch(&self) {
        self.inner.borrow_mut().batch_depth += 1;
    }

    pub(crate) fn exit_batch(&self) {
        self.inner.borrow_mut().batch_depth -= 1;
        if !std::thread::panicking() {
            self.flush();
        }
    }

    fn flush(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.batch_depth > 0 || inner.flushing {
                return;
            }
            inner.flushing = true;
        }
        let _restore = on_drop(|| self.inner.borrow_mut().flushing = false);
        loop {
            let next = {
                let mut inner = self.inner.borrow_mut();
                let Some((_, id)) = inner.pending.pop_first() else {
                    break;
                };
                inner.computation_notifiers.get(&id).cloned()
            };
            if let Some((_, notify)) = next {
                notify();
            }
        }
    }

    fn clear_sources(&self, comp: ComputationId) {
        let mut inner = self.inner.borrow_mut();
        if let Some(old_sources) = inner.computation_sources.remove(&comp) {
            for sig in old_sources {
                if let Some(subs) = inner.signal_subscribers.get_mut(&sig) {
                    subs.remove(&comp);
                    if subs.is_empty() {
                        inner.signal_subscribers.remove(&sig);
                    }
                }
            }
        }
    }

    fn detach_computation(&self, comp: ComputationId) {
        self.clear_sources(comp);
        let removed = self.inner.borrow_mut().computation_notifiers.remove(&comp);
        if let Some((phase, _)) = removed {
            self.inner.borrow_mut().pending.remove(&(phase, comp));
        }
    }

    /// Returns the active subscriber count for diagnostics and leak checks.
    #[must_use]
    pub fn subscriber_count(&self, signal_id: SignalId) -> usize {
        self.inner
            .borrow()
            .signal_subscribers
            .get(&signal_id)
            .map_or(0, HashSet::len)
    }
}
