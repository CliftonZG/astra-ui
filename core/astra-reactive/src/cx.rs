//! Ergonomic, zero-boilerplate reactive API powered by an implicit thread-local runtime.
//!
//! [`CxSignal<T>`] and [`CxMemo<T>`] are `Copy` handles — even when `T` is not `Copy` —
//! so you can pass them into multiple closures and UI callbacks with zero `.clone()` noise
//! and zero `&runtime` / `scope` plumbing.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

use crate::memo::{Effect, Memo};
use crate::scheduler::{batch, untracked};
use crate::scope::{ReactiveRuntime, ScopeId, SignalId};

struct LocalReactiveCx {
    runtime: ReactiveRuntime,
    scope_stack: Vec<ScopeId>,
    values: HashMap<SignalId, Rc<RefCell<Box<dyn Any>>>>,
    effects: HashMap<ScopeId, Vec<Effect>>,
    memos: HashMap<SignalId, Box<dyn Any>>,
}

impl LocalReactiveCx {
    fn new() -> Self {
        let runtime = ReactiveRuntime::new();
        let root = runtime.create_scope(None);
        Self {
            runtime,
            scope_stack: vec![root],
            values: HashMap::new(),
            effects: HashMap::new(),
            memos: HashMap::new(),
        }
    }

    fn current_scope(&self) -> ScopeId {
        if let Some(&scope) = self.scope_stack.last() {
            scope
        } else {
            self.runtime.create_scope(None)
        }
    }
}

thread_local! {
    static ACTIVE_CX: RefCell<Option<LocalReactiveCx>> = const { RefCell::new(None) };
}

fn ensure_cx<R>(f: impl FnOnce(&mut LocalReactiveCx) -> R) -> R {
    ACTIVE_CX.with(|slot| {
        let mut guard = slot.borrow_mut();
        if guard.is_none() {
            *guard = Some(LocalReactiveCx::new());
        }
        f(guard.as_mut().expect("cx initialized"))
    })
}

/// Runs `f` inside a fresh child reactive scope and disposes its effects/cleanups on exit.
pub fn with_reactive_scope<R>(f: impl FnOnce() -> R) -> R {
    let (runtime, scope) = ensure_cx(|cx| {
        let parent = cx.current_scope();
        let child = cx.runtime.create_scope(Some(parent));
        cx.scope_stack.push(child);
        (cx.runtime.clone(), child)
    });
    let out = f();
    ensure_cx(|cx| {
        cx.scope_stack.pop();
        cx.effects.remove(&scope);
    });
    runtime.dispose_scope(scope);
    out
}

/// `Copy` reactive signal handle referencing a value in the current thread-local runtime.
pub struct CxSignal<T> {
    id: SignalId,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Clone for CxSignal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for CxSignal<T> {}

impl<T> PartialEq for CxSignal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T> Eq for CxSignal<T> {}

impl<T: 'static> CxSignal<T> {
    /// Returns the stable identifier of this signal.
    #[must_use]
    pub fn id(self) -> SignalId {
        self.id
    }

    /// Reads the value by reference while recording a reactive dependency.
    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        let (rt, cell) = ensure_cx(|cx| {
            let cell = cx
                .values
                .get(&self.id)
                .cloned()
                .expect("signal not found in the current reactive runtime: `signal`/`memo` handles are single-threaded and must be used on the thread that created them, only while their owning scope is alive");
            (cx.runtime.clone(), cell)
        });
        rt.track_read(self.id);
        let borrowed = cell.borrow();
        let typed = borrowed.downcast_ref::<T>().expect("signal read at the wrong type: this handle was created with a different `T` than the one used here");
        f(typed)
    }

    /// Reads a cloned copy while recording a reactive dependency.
    #[must_use]
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }

    /// Replaces the value and notifies subscribers (safe against re-entrant effect reads).
    pub fn set(self, next: T) {
        let (rt, cell) = ensure_cx(|cx| {
            let cell = cx
                .values
                .get(&self.id)
                .cloned()
                .expect("signal not found in the current reactive runtime: `signal`/`memo` handles are single-threaded and must be used on the thread that created them, only while their owning scope is alive");
            (cx.runtime.clone(), cell)
        });
        {
            let mut borrowed = cell.borrow_mut();
            *borrowed = Box::new(next);
        }
        rt.notify_signal(self.id);
    }

    /// Replaces the value and notifies subscribers only when `next != current`.
    pub fn set_if_changed(self, next: T)
    where
        T: PartialEq,
    {
        let (rt, cell) = ensure_cx(|cx| {
            let cell = cx
                .values
                .get(&self.id)
                .cloned()
                .expect("signal not found in the current reactive runtime: `signal`/`memo` handles are single-threaded and must be used on the thread that created them, only while their owning scope is alive");
            (cx.runtime.clone(), cell)
        });
        let changed = {
            let mut borrowed = cell.borrow_mut();
            let cur = borrowed.downcast_mut::<T>().expect("signal written at the wrong type: this handle was created with a different `T` than the one used here");
            if *cur == next {
                false
            } else {
                *cur = next;
                true
            }
        };
        if changed {
            rt.notify_signal(self.id);
        }
    }

    /// Mutates the value in place and notifies subscribers.
    pub fn update(self, f: impl FnOnce(&mut T)) {
        let (rt, cell) = ensure_cx(|cx| {
            let cell = cx
                .values
                .get(&self.id)
                .cloned()
                .expect("signal not found in the current reactive runtime: `signal`/`memo` handles are single-threaded and must be used on the thread that created them, only while their owning scope is alive");
            (cx.runtime.clone(), cell)
        });
        {
            let mut borrowed = cell.borrow_mut();
            let cur = borrowed.downcast_mut::<T>().expect("signal written at the wrong type: this handle was created with a different `T` than the one used here");
            f(cur);
        }
        rt.notify_signal(self.id);
    }
}

/// `Copy` read-only memo handle backed by [`Memo::new_eq`] (automatic equality cutoff).
pub struct CxMemo<T> {
    id: SignalId,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Clone for CxMemo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for CxMemo<T> {}

impl<T: Clone + 'static> CxMemo<T> {
    /// Reads the memoized value while tracking a reactive dependency.
    #[must_use]
    pub fn get(self) -> T {
        let (rt, cell) = ensure_cx(|cx| {
            let cell = cx
                .values
                .get(&self.id)
                .cloned()
                .expect("memo not found in the current reactive runtime: `memo` handles are single-threaded and must be used on the thread that created them, only while their owning scope is alive");
            (cx.runtime.clone(), cell)
        });
        rt.track_read(self.id);
        let borrowed = cell.borrow();
        borrowed.downcast_ref::<T>().expect("memo read at the wrong type: this handle was created with a different `T` than the one used here").clone()
    }
}

/// Creates a `Copy` reactive signal without passing `&ReactiveRuntime`.
#[must_use]
pub fn signal<T: 'static>(initial: T) -> CxSignal<T> {
    ensure_cx(|cx| {
        let id = cx.runtime.alloc_signal_id();
        cx.values
            .insert(id, Rc::new(RefCell::new(Box::new(initial))));
        CxSignal {
            id,
            _marker: PhantomData,
        }
    })
}

/// Creates a `Copy` derived memo with automatic equality cutoff (`Memo::new_eq`).
#[must_use]
pub fn memo<T: Clone + PartialEq + 'static>(f: impl Fn() -> T + 'static) -> CxMemo<T> {
    let (rt, scope, out_id) = ensure_cx(|cx| {
        let out_id = cx.runtime.alloc_signal_id();
        (cx.runtime.clone(), cx.current_scope(), out_id)
    });
    let inner = Memo::new_eq(&rt, scope, f);
    let initial = inner.get();
    let out_cell: Rc<RefCell<Box<dyn Any>>> = Rc::new(RefCell::new(Box::new(initial)));
    ensure_cx(|cx| {
        cx.values.insert(out_id, Rc::clone(&out_cell));
        cx.memos.insert(out_id, Box::new(inner.clone()));
    });

    // Bridge memo changes into the Copy CxMemo signal slot so downstream effects stay fine-grained.
    let eff = Effect::new(&rt, scope, {
        let inner = inner.clone();
        let rt = rt.clone();
        let out_cell = Rc::clone(&out_cell);
        move || {
            let val = inner.get();
            let changed = {
                let mut b = out_cell.borrow_mut();
                let cur = b.downcast_mut::<T>().expect("memo updated at the wrong type: this handle was created with a different `T` than the one used here");
                if *cur == val {
                    false
                } else {
                    *cur = val;
                    true
                }
            };
            if changed {
                rt.notify_signal(out_id);
            }
        }
    });
    ensure_cx(|cx| {
        cx.effects.entry(scope).or_default().push(eff);
    });

    CxMemo {
        id: out_id,
        _marker: PhantomData,
    }
}

/// Registers a reactive effect owned by the current scope.
pub fn effect(f: impl Fn() + 'static) {
    let (rt, scope) = ensure_cx(|cx| (cx.runtime.clone(), cx.current_scope()));
    let eff = Effect::new(&rt, scope, f);
    ensure_cx(|cx| {
        cx.effects.entry(scope).or_default().push(eff);
    });
}

/// Batches multiple signal writes so subscribers run once.
pub fn batch_updates<R>(f: impl FnOnce() -> R) -> R {
    let rt = ensure_cx(|cx| cx.runtime.clone());
    batch(&rt, f)
}

/// Reads signals inside `f` without subscribing the active computation.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let rt = ensure_cx(|cx| cx.runtime.clone());
    untracked(&rt, f)
}

/// Registers a cleanup callback invoked when the current reactive scope is disposed.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    ensure_cx(|cx| {
        let scope = cx.current_scope();
        cx.runtime.on_cleanup(scope, f);
    });
}

/// Provides a typed context value on the current reactive scope for descendant reads.
pub fn provide_context<T: 'static>(value: T) {
    ensure_cx(|cx| {
        let scope = cx.current_scope();
        cx.runtime.provide_context(scope, value);
    });
}

/// Looks up the nearest ancestor context value of type `T` from the current reactive scope.
#[must_use]
pub fn use_context<T: Clone + 'static>() -> Option<T> {
    ensure_cx(|cx| {
        let scope = cx.current_scope();
        cx.runtime.use_context::<T>(scope).map(|rc| (*rc).clone())
    })
}
