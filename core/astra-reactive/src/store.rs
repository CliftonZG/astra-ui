//! Fine-grained reactive [`Store<T>`] and [`FieldLens`] inspired by Floem's `store` / SolidJS stores.
//!
//! Mutating one nested field only bumps the field's version and notifies subscribers when the
//! projected value actually changes (`PartialEq`).

use std::cell::RefCell;
use std::rc::Rc;

/// Observable container holding a struct `T` with fine-grained [`FieldLens`] projections.
pub struct Store<T> {
    inner: Rc<RefCell<T>>,
    version: Rc<RefCell<u64>>,
}

impl<T> Clone for Store<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
            version: Rc::clone(&self.version),
        }
    }
}

impl<T: 'static> Store<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        Self {
            inner: Rc::new(RefCell::new(value)),
            version: Rc::new(RefCell::new(0)),
        }
    }

    /// Reads the root struct via closure without cloning.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.inner.borrow())
    }

    /// Mutates the root struct and increments the store version.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        f(&mut self.inner.borrow_mut());
        let mut v = self.version.borrow_mut();
        *v = v.saturating_add(1);
    }

    #[must_use]
    pub fn version(&self) -> u64 {
        *self.version.borrow()
    }

    /// Creates a fine-grained lens targeting a single field `F` of `T`.
    #[must_use]
    pub fn lens<F, G, S>(&self, get: G, set: S) -> FieldLens<T, F>
    where
        F: Clone + PartialEq + 'static,
        G: Fn(&T) -> F + 'static,
        S: Fn(&mut T, F) + 'static,
    {
        let initial = get(&self.inner.borrow());
        FieldLens {
            store: self.clone(),
            get: Rc::new(get),
            set: Rc::new(set),
            last_seen: Rc::new(RefCell::new(initial)),
            field_version: Rc::new(RefCell::new(0)),
        }
    }
}

type LensGetter<T, F> = Rc<dyn Fn(&T) -> F>;
type LensSetter<T, F> = Rc<dyn Fn(&mut T, F)>;

/// Projected reactive handle to a single nested field inside a [`Store<T>`].
pub struct FieldLens<T, F> {
    store: Store<T>,
    get: LensGetter<T, F>,
    set: LensSetter<T, F>,
    last_seen: Rc<RefCell<F>>,
    field_version: Rc<RefCell<u64>>,
}

impl<T: 'static, F: Clone + PartialEq + 'static> FieldLens<T, F> {
    /// Reads the projected field value.
    #[must_use]
    pub fn get(&self) -> F {
        (self.get)(&self.store.inner.borrow())
    }

    /// Updates this field; returns `true` only if the value actually changed.
    pub fn set(&self, value: F) -> bool {
        let current = self.get();
        if current == value {
            return false;
        }
        (self.set)(&mut self.store.inner.borrow_mut(), value.clone());
        *self.last_seen.borrow_mut() = value;
        {
            let mut fv = self.field_version.borrow_mut();
            *fv = fv.saturating_add(1);
        }
        {
            let mut sv = self.store.version.borrow_mut();
            *sv = sv.saturating_add(1);
        }
        true
    }

    /// Checks whether this specific field changed since the last [`Self::poll_changed`] call.
    pub fn poll_changed(&self) -> bool {
        let current = self.get();
        let mut last = self.last_seen.borrow_mut();
        if *last != current {
            *last = current;
            let mut fv = self.field_version.borrow_mut();
            *fv = fv.saturating_add(1);
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn field_version(&self) -> u64 {
        *self.field_version.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq)]
    struct Profile {
        name: String,
        unread: u32,
    }

    #[test]
    fn store_lens_only_notifies_changed_fields() {
        let store = Store::new(Profile {
            name: "Kai".into(),
            unread: 3,
        });
        let name = store.lens(|p| p.name.clone(), |p, v| p.name = v);
        let unread = store.lens(|p| p.unread, |p, v| p.unread = v);

        assert!(name.set("Lin".into()));
        assert!(!name.set("Lin".into())); // no-op
        assert!(!unread.poll_changed()); // unrelated field untouched
        assert_eq!(name.field_version(), 1);
        assert_eq!(unread.field_version(), 0);

        store.update(|p| p.unread = 7);
        assert!(unread.poll_changed());
        assert!(!name.poll_changed());
        assert_eq!(unread.get(), 7);
    }
}
