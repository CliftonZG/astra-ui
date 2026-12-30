//! Copyable handles to signals and memos owned by the current UI thread.

use crate::scope::on_drop;
use crate::{batch, Effect, Memo, ReactiveRuntime, ScopeId, Signal, SignalId};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

struct LocalReactiveCx {
    runtime: ReactiveRuntime,
    current: ScopeId,
    values: HashMap<SignalId, Box<dyn Any>>,
    owned: HashMap<ScopeId, Vec<SignalId>>,
}

impl LocalReactiveCx {
    fn new() -> Self {
        let runtime = ReactiveRuntime::new();
        let current = runtime.create_scope(None);
        Self {
            runtime,
            current,
            values: HashMap::new(),
            owned: HashMap::new(),
        }
    }

    fn insert(&mut self, id: SignalId, value: impl Any) {
        self.values.insert(id, Box::new(value));
        self.owned.entry(self.current).or_default().push(id);
    }
}

thread_local! {
    static ACTIVE_CX: RefCell<LocalReactiveCx> = RefCell::new(LocalReactiveCx::new());
}

fn current() -> (ReactiveRuntime, ScopeId) {
    ACTIVE_CX.with_borrow(|cx| (cx.runtime.clone(), cx.current))
}

// Clone only the runtime handle; release the context borrow before user code runs.
fn lookup<T: Clone + 'static>(id: SignalId) -> T {
    ACTIVE_CX.with_borrow(|cx| {
        cx.values.get(&id).and_then(|v| v.downcast_ref::<T>()).cloned().expect(
            "this reactive scope has ended; create the signal or memo in a scope that outlives its readers",
        )
    })
}

/// Run `f` in a child scope. Effects detach and cleanups run before owned values drop.
pub fn with_reactive_scope<R>(f: impl FnOnce() -> R) -> R {
    let (runtime, parent) = current();
    let scope = runtime.create_scope(Some(parent));
    ACTIVE_CX.with_borrow_mut(|cx| cx.current = scope);
    let _exit = on_drop(|| {
        ACTIVE_CX.with_borrow_mut(|cx| cx.current = parent);
        let _release = on_drop(|| {
            // Destructors can themselves access signals, so drop outside the borrow.
            let ids = ACTIVE_CX.with_borrow_mut(|cx| cx.owned.remove(&scope));
            for id in ids.into_iter().flatten() {
                drop(ACTIVE_CX.with_borrow_mut(|cx| cx.values.remove(&id)));
            }
        });
        runtime.dispose_scope(scope);
    });
    f()
}

/// `Copy` handle to a signal on the UI thread. Send data to the UI, keeping handles local.
///
/// ```compile_fail
/// let count = astra_reactive::signal(1);
/// std::thread::spawn(move || count.set(2));
/// ```
#[derive(Debug)]
pub struct CxSignal<T> {
    id: SignalId,
    _marker: PhantomData<Rc<T>>,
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
    /// Identifier within the current thread's runtime.
    #[must_use]
    pub fn id(self) -> SignalId {
        self.id
    }

    /// Read by reference, tracking this computation as a subscriber.
    pub fn with<R>(self, f: impl FnOnce(&T) -> R) -> R {
        lookup::<Signal<T>>(self.id).with(f)
    }

    /// Read a clone of the value.
    #[must_use]
    pub fn get(self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }

    /// Replace the value and notify subscribers.
    pub fn set(self, next: T) {
        lookup::<Signal<T>>(self.id).set(next);
    }

    /// Notify subscribers only when the value changes.
    pub fn set_if_changed(self, next: T)
    where
        T: PartialEq,
    {
        lookup::<Signal<T>>(self.id).set_if_changed(next);
    }

    /// Update the value in place and notify subscribers.
    pub fn update(self, f: impl FnOnce(&mut T)) {
        lookup::<Signal<T>>(self.id).update(f);
    }
}

/// `Copy` handle to a derived value on the UI thread.
///
/// ```compile_fail
/// let total = astra_reactive::memo(|| 42);
/// std::thread::spawn(move || total.get());
/// ```
pub struct CxMemo<T> {
    id: SignalId,
    _marker: PhantomData<Rc<T>>,
}

impl<T> Clone for CxMemo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for CxMemo<T> {}

impl<T: Clone + 'static> CxMemo<T> {
    /// Read the cached result while recording the dependency.
    #[must_use]
    pub fn get(self) -> T {
        lookup::<Memo<T>>(self.id).get()
    }
}

/// Create a signal in the current scope.
#[must_use]
pub fn signal<T: 'static>(initial: T) -> CxSignal<T> {
    let signal = Signal::new(&current().0, initial);
    let id = signal.id();
    ACTIVE_CX.with_borrow_mut(|cx| cx.insert(id, signal));
    CxSignal {
        id,
        _marker: PhantomData,
    }
}

/// Derive a value and notify subscribers only when the result changes.
#[must_use]
pub fn memo<T: Clone + PartialEq + 'static>(f: impl Fn() -> T + 'static) -> CxMemo<T> {
    let (runtime, scope) = current();
    let memo = Memo::new_eq(&runtime, scope, f);
    let id = memo.out_id;
    ACTIVE_CX.with_borrow_mut(|cx| cx.insert(id, memo));
    CxMemo {
        id,
        _marker: PhantomData,
    }
}

/// Register a reactive effect owned by the current scope.
pub fn effect(f: impl Fn() + 'static) {
    let (runtime, scope) = current();
    Effect::new(&runtime, scope, f);
}

/// Batch writes so effects see settled values.
pub fn batch_updates<R>(f: impl FnOnce() -> R) -> R {
    batch(&current().0, f)
}

/// Read signals without subscribing the active computation.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    current().0.untracked(f)
}

/// Run a callback when this scope ends.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    let (runtime, scope) = current();
    runtime.on_cleanup(scope, f);
}

/// Provide a context value to descendant scopes.
pub fn provide_context<T: 'static>(value: T) {
    let (runtime, scope) = current();
    runtime.provide_context(scope, value);
}

/// Look up the nearest value of type `T`.
#[must_use]
pub fn use_context<T: Clone + 'static>() -> Option<T> {
    let (runtime, scope) = current();
    runtime.use_context::<T>(scope).map(|rc| (*rc).clone())
}
