//! Zero-copy lens projections over [`CxSignal`], inspired by Dioxus's `MappedSignal`.
//!
//! Lets components read and mutate a single nested field of a larger reactive struct
//! without cloning the outer struct or manually splitting every field into separate signals.

use crate::cx::CxSignal;

/// Read-only zero-copy projection into a sub-value `U` of a [`CxSignal<T>`].
pub struct MappedSignal<T, U> {
    source: CxSignal<T>,
    project: fn(&T) -> &U,
}

impl<T, U> Clone for MappedSignal<T, U> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, U> Copy for MappedSignal<T, U> {}

impl<T: 'static, U: 'static> MappedSignal<T, U> {
    /// Creates a read-only projection using a zero-allocation accessor function.
    #[must_use]
    pub fn new(source: CxSignal<T>, project: fn(&T) -> &U) -> Self {
        Self { source, project }
    }

    /// Reads the projected field by reference while subscribing to `source`.
    pub fn with<R>(self, f: impl FnOnce(&U) -> R) -> R {
        self.source.with(|root| f((self.project)(root)))
    }

    /// Reads a cloned copy of the projected field while subscribing to `source`.
    #[must_use]
    pub fn get(self) -> U
    where
        U: Clone,
    {
        self.with(Clone::clone)
    }
}

/// Read-write zero-copy projection into a mutable field `U` of a [`CxSignal<T>`].
pub struct MappedMutSignal<T, U> {
    source: CxSignal<T>,
    project: fn(&T) -> &U,
    project_mut: fn(&mut T) -> &mut U,
}

impl<T, U> Clone for MappedMutSignal<T, U> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, U> Copy for MappedMutSignal<T, U> {}

impl<T: 'static, U: 'static> MappedMutSignal<T, U> {
    /// Creates a read-write projection using zero-allocation field accessors.
    #[must_use]
    pub fn new(
        source: CxSignal<T>,
        project: fn(&T) -> &U,
        project_mut: fn(&mut T) -> &mut U,
    ) -> Self {
        Self {
            source,
            project,
            project_mut,
        }
    }

    /// Reads the projected field by reference while subscribing to `source`.
    pub fn with<R>(self, f: impl FnOnce(&U) -> R) -> R {
        self.source.with(|root| f((self.project)(root)))
    }

    /// Reads a cloned copy of the projected field while subscribing to `source`.
    #[must_use]
    pub fn get(self) -> U
    where
        U: Clone,
    {
        self.with(Clone::clone)
    }

    /// Replaces the projected field in place without cloning the outer `T`.
    pub fn set(self, next: U) {
        self.source.update(|root| *(self.project_mut)(root) = next);
    }

    /// Replaces the projected field and notifies subscribers only when `next != current`.
    pub fn set_if_changed(self, next: U)
    where
        U: PartialEq,
    {
        let unchanged = self.with(|cur| *cur == next);
        if !unchanged {
            self.set(next);
        }
    }

    /// Mutates the projected field in place without cloning the outer `T`.
    pub fn update(self, f: impl FnOnce(&mut U)) {
        self.source.update(|root| f((self.project_mut)(root)));
    }
}

impl<T: 'static> CxSignal<T> {
    /// Returns a `Copy`, read-only zero-copy projection into a field of `T`.
    #[must_use]
    pub fn map_read<U: 'static>(self, project: fn(&T) -> &U) -> MappedSignal<T, U> {
        MappedSignal::new(self, project)
    }

    /// Returns a `Copy`, read-write zero-copy projection into a field of `T`.
    #[must_use]
    pub fn map_mut<U: 'static>(
        self,
        project: fn(&T) -> &U,
        project_mut: fn(&mut T) -> &mut U,
    ) -> MappedMutSignal<T, U> {
        MappedMutSignal::new(self, project, project_mut)
    }
}

#[cfg(test)]
mod tests {
    use crate::cx::{effect, signal, with_reactive_scope};
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Debug, Clone, PartialEq)]
    struct Profile {
        name: String,
        age: u32,
    }

    #[test]
    fn mapped_signal_reads_and_mutates_without_cloning_outer_struct() {
        with_reactive_scope(|| {
            let profile = signal(Profile {
                name: "Alex".into(),
                age: 25,
            });
            let name = profile.map_read(|p| &p.name);
            let age = profile.map_mut(|p| &p.age, |p| &mut p.age);

            assert_eq!(name.with(String::len), 4);
            assert_eq!(age.get(), 25);

            let runs = Rc::new(Cell::new(0));
            let runs_c = Rc::clone(&runs);
            effect(move || {
                let _ = age.get();
                runs_c.set(runs_c.get() + 1);
            });
            assert_eq!(runs.get(), 1);

            // Equal write must NOT notify subscribers.
            age.set_if_changed(25);
            assert_eq!(runs.get(), 1);

            // Distinct update notifies subscribers and preserves sibling field.
            age.update(|a| *a += 1);
            assert_eq!(age.get(), 26);
            assert_eq!(name.get(), "Alex");
            assert_eq!(runs.get(), 2);
        });
    }
}
