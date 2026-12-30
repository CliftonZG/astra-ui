//! Glitch-free derived computations (`Memo`) with optional equality backdating cutoff,
//! and auto-tracking side effects (`Effect`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::scope::{on_drop, ComputationId, Phase, ReactiveRuntime, ScopeId, SignalId};

/// Derived computation that caches its output and tracks downstream subscribers via its own
/// output [`SignalId`].
///
/// Use [`Memo::new_eq`] for `PartialEq` values to halt downstream propagation whenever a
/// recomputation produces the same value as before (SolidJS / Salsa backdating cutoff).
pub struct Memo<T> {
    runtime: ReactiveRuntime,
    comp_id: ComputationId,
    pub(crate) out_id: SignalId,
    compute: Rc<dyn Fn() -> T>,
    cached: Rc<RefCell<Option<T>>>,
    dirty: Rc<Cell<bool>>,
}

impl<T: 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        Self {
            runtime: self.runtime.clone(),
            comp_id: self.comp_id,
            out_id: self.out_id,
            compute: Rc::clone(&self.compute),
            cached: Rc::clone(&self.cached),
            dirty: Rc::clone(&self.dirty),
        }
    }
}

impl<T: Clone + 'static> Memo<T> {
    /// Creates a lazy memo owned by `scope` (works for non-`PartialEq` types).
    #[must_use]
    pub fn new(runtime: &ReactiveRuntime, scope: ScopeId, f: impl Fn() -> T + 'static) -> Self {
        let out_id = runtime.alloc_signal_id();
        let dirty = Rc::new(Cell::new(true));
        let dirty_ref = Rc::clone(&dirty);
        let rt_notify = runtime.clone();
        let notifier = Rc::new(move || {
            dirty_ref.set(true);
            rt_notify.notify_signal(out_id);
        });
        let comp_id = runtime.alloc_computation(scope, Phase::Derive, notifier);
        Self {
            runtime: runtime.clone(),
            comp_id,
            out_id,
            compute: Rc::new(f),
            cached: Rc::new(RefCell::new(None)),
            dirty,
        }
    }

    /// Creates an equality-cutoff memo owned by `scope`.
    ///
    /// When an upstream signal changes, this memo recomputes immediately and compares
    /// `next != prev`. Downstream subscribers are notified **only** when the value changed.
    #[must_use]
    pub fn new_eq(runtime: &ReactiveRuntime, scope: ScopeId, f: impl Fn() -> T + 'static) -> Self
    where
        T: PartialEq,
    {
        let out_id = runtime.alloc_signal_id();
        let compute: Rc<dyn Fn() -> T> = Rc::new(f);
        let cached: Rc<RefCell<Option<T>>> = Rc::new(RefCell::new(None));
        let dirty = Rc::new(Cell::new(false));
        let comp_slot: Rc<Cell<Option<ComputationId>>> = Rc::new(Cell::new(None));

        let rt_ref = runtime.clone();
        let compute_ref = Rc::clone(&compute);
        let cached_ref = Rc::clone(&cached);
        let comp_slot_ref = Rc::clone(&comp_slot);

        let notifier = Rc::new(move || {
            let Some(cid) = comp_slot_ref.get() else {
                return;
            };
            let next = rt_ref.run_tracked(cid, || compute_ref());
            let changed = {
                let mut slot = cached_ref.borrow_mut();
                if slot.as_ref() == Some(&next) {
                    false
                } else {
                    *slot = Some(next);
                    true
                }
            };
            if changed {
                rt_ref.notify_signal(out_id);
            }
        });

        let comp_id = runtime.alloc_computation(scope, Phase::Derive, notifier);
        comp_slot.set(Some(comp_id));

        let initial = runtime.run_tracked(comp_id, || compute());
        *cached.borrow_mut() = Some(initial);

        Self {
            runtime: runtime.clone(),
            comp_id,
            out_id,
            compute,
            cached,
            dirty,
        }
    }

    /// Returns the derived value, recording a dependency on this memo's output signal.
    #[must_use]
    pub fn get(&self) -> T {
        self.runtime.track_read(self.out_id);
        if self.dirty.get() || self.cached.borrow().is_none() {
            let compute = Rc::clone(&self.compute);
            let value = self.runtime.run_tracked(self.comp_id, || compute());
            *self.cached.borrow_mut() = Some(value);
            self.dirty.set(false);
        }
        self.cached
            .borrow()
            .as_ref()
            .cloned()
            .expect("memo populated above")
    }
}

/// Auto-tracking reactive side effect bound to an ownership [`ScopeId`].
pub struct Effect {
    comp_id: ComputationId,
}

impl Effect {
    /// Creates and immediately runs an effect inside `scope`.
    pub fn new(runtime: &ReactiveRuntime, scope: ScopeId, f: impl Fn() + 'static) -> Self {
        let run_fn: Rc<dyn Fn()> = Rc::new(f);
        let running = Rc::new(Cell::new(false));
        let rt_clone = runtime.clone();
        let comp_slot: Rc<Cell<Option<ComputationId>>> = Rc::new(Cell::new(None));

        let comp_slot_ref = Rc::clone(&comp_slot);
        let run_ref = Rc::clone(&run_fn);
        let running_ref = Rc::clone(&running);

        let notifier = Rc::new(move || {
            if running_ref.get() {
                return;
            }
            if let Some(cid) = comp_slot_ref.get() {
                running_ref.set(true);
                let _restore = on_drop(|| running_ref.set(false));
                rt_clone.run_tracked(cid, || run_ref());
            }
        });

        let comp_id = runtime.alloc_computation(scope, Phase::Effect, notifier.clone());
        comp_slot.set(Some(comp_id));
        notifier();
        Self { comp_id }
    }

    /// Returns the computation ID backing this effect.
    #[must_use]
    pub fn id(&self) -> ComputationId {
        self.comp_id
    }
}
