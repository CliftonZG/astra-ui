//! Typed application-wide global singleton store, inspired by GPUI's `Global`.
//!
//! Lets apps store shared state (user preferences, active theme config, HTTP client, feature flags)
//! by Rust type without threading extra parameters through every widget builder.

use std::any::{Any, TypeId};
use std::collections::HashMap;

/// Type-indexed container for application-wide global singletons.
#[derive(Debug, Default)]
pub struct Globals {
    entries: HashMap<TypeId, Box<dyn Any>>,
}

impl Globals {
    /// Creates an empty global store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces the global singleton of type `T`.
    pub fn set<T: 'static>(&mut self, value: T) {
        self.entries.insert(TypeId::of::<T>(), Box::new(value));
    }

    /// Returns a shared reference to the global singleton of type `T`, if present.
    #[must_use]
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.entries.get(&TypeId::of::<T>())?.downcast_ref::<T>()
    }

    /// Returns a mutable reference to the global singleton of type `T`, if present.
    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.entries
            .get_mut(&TypeId::of::<T>())?
            .downcast_mut::<T>()
    }

    /// Returns `true` if a global of type `T` is registered.
    #[must_use]
    pub fn has<T: 'static>(&self) -> bool {
        self.entries.contains_key(&TypeId::of::<T>())
    }

    /// Removes and returns the global singleton of type `T`, if present.
    pub fn remove<T: 'static>(&mut self) -> Option<T> {
        self.entries
            .remove(&TypeId::of::<T>())
            .and_then(|boxed| boxed.downcast::<T>().ok())
            .map(|b| *b)
    }

    /// Mutates the global singleton of type `T`, initializing it with `Default::default()` first
    /// if absent.
    pub fn update_or_default<T: Default + 'static>(&mut self, f: impl FnOnce(&mut T)) {
        let entry = self
            .entries
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(T::default()));
        if let Some(typed) = entry.downcast_mut::<T>() {
            f(typed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq, Eq)]
    struct CounterGlobal(u32);

    #[test]
    fn globals_set_get_update_and_remove_by_type() {
        let mut globals = Globals::new();
        assert!(!globals.has::<CounterGlobal>());
        globals.update_or_default::<CounterGlobal>(|c| c.0 += 5);
        assert_eq!(globals.get::<CounterGlobal>(), Some(&CounterGlobal(5)));

        globals.set("dark".to_string());
        assert_eq!(globals.get::<String>().map(String::as_str), Some("dark"));
        assert_eq!(globals.remove::<CounterGlobal>(), Some(CounterGlobal(5)));
        assert!(!globals.has::<CounterGlobal>());
    }
}
