//! Fine-grained reactive primitives: `Signal`, `ReadSignal`, `State`, and `Store`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::scope::{ReactiveRuntime, SignalId};

/// Fine-grained single-threaded reactive signal.
pub struct Signal<T> {
    runtime: ReactiveRuntime,
    id: SignalId,
    value: Rc<RefCell<T>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            runtime: self.runtime.clone(),
            id: self.id,
            value: Rc::clone(&self.value),
        }
    }
}

impl<T> Signal<T> {
    /// Creates a new signal inside `runtime`.
    #[must_use]
    pub fn new(runtime: &ReactiveRuntime, initial: T) -> Self {
        Self {
            runtime: runtime.clone(),
            id: runtime.alloc_signal_id(),
            value: Rc::new(RefCell::new(initial)),
        }
    }

    /// Returns the stable identifier of this signal.
    #[must_use]
    pub fn id(&self) -> SignalId {
        self.id
    }

    /// Reads the value by reference while recording a reactive dependency.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.runtime.track_read(self.id);
        let borrowed = self.value.borrow();
        f(&*borrowed)
    }

    /// Reads a cloned copy while recording a reactive dependency.
    #[must_use]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }

    /// Replaces the value and notifies subscribers.
    pub fn set(&self, next: T) {
        *self.value.borrow_mut() = next;
        self.runtime.notify_signal(self.id);
    }

    /// Replaces the value only if it differs from the current value.
    pub fn set_if_changed(&self, next: T)
    where
        T: PartialEq,
    {
        let changed = {
            let mut cur = self.value.borrow_mut();
            if *cur == next {
                false
            } else {
                *cur = next;
                true
            }
        };
        if changed {
            self.runtime.notify_signal(self.id);
        }
    }

    /// Mutates the value in place and notifies subscribers.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        {
            let mut cur = self.value.borrow_mut();
            f(&mut *cur);
        }
        self.runtime.notify_signal(self.id);
    }

    /// Projects a read-only handle that prevents external mutation.
    #[must_use]
    pub fn read_only(&self) -> ReadSignal<T> {
        ReadSignal {
            inner: self.clone(),
        }
    }
}

/// Read-only view of a [`Signal<T>`].
pub struct ReadSignal<T> {
    inner: Signal<T>,
}

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> ReadSignal<T> {
    /// Reads the value by reference while recording a dependency.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.inner.with(f)
    }

    /// Reads a cloned value while recording a dependency.
    #[must_use]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.get()
    }
}

/// Local mutable component state wrapper backed by a [`Signal<T>`].
pub struct State<T> {
    signal: Signal<T>,
}

impl<T> Clone for State<T> {
    fn clone(&self) -> Self {
        Self {
            signal: self.signal.clone(),
        }
    }
}

impl<T> State<T> {
    /// Creates a new local component state cell.
    #[must_use]
    pub fn new(runtime: &ReactiveRuntime, initial: T) -> Self {
        Self {
            signal: Signal::new(runtime, initial),
        }
    }

    /// Reads the current state value reactively.
    #[must_use]
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.signal.get()
    }

    /// Replaces the state value and invalidates subscribers.
    pub fn set(&self, next: T) {
        self.signal.set(next);
    }

    /// Mutates the state value in place and invalidates subscribers.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        self.signal.update(f);
    }
}

/// Shared application-level store providing per-key fine-grained reactivity.
pub struct Store<T> {
    runtime: ReactiveRuntime,
    entries: Rc<RefCell<HashMap<String, Signal<T>>>>,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Self {
            runtime: self.runtime.clone(),
            entries: Rc::clone(&self.entries),
        }
    }
}

impl<T> Store<T> {
    /// Creates a new empty shared store.
    #[must_use]
    pub fn new(runtime: &ReactiveRuntime) -> Self {
        Self {
            runtime: runtime.clone(),
            entries: Rc::new(RefCell::new(HashMap::new())),
        }
    }

    /// Inserts or updates `key`, notifying only observers of that key.
    pub fn set(&self, key: impl Into<String>, value: T) {
        let key_str = key.into();
        let existing = self.entries.borrow().get(&key_str).cloned();
        if let Some(sig) = existing {
            sig.set(value);
        } else {
            let sig = Signal::new(&self.runtime, value);
            self.entries.borrow_mut().insert(key_str, sig);
        }
    }

    /// Reads `key` reactively if present.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<T>
    where
        T: Clone,
    {
        self.entries.borrow().get(key).map(Signal::get)
    }

    /// Removes `key` from the store.
    pub fn remove(&self, key: &str) -> bool {
        self.entries.borrow_mut().remove(key).is_some()
    }
}
