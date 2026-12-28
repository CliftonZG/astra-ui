//! Dirty-state navigation guard helpers for [`NavStack`].
//!
//! Keeps `nav_stack.rs` focused while supporting enterprise unsaved-change prompts
//! and in-flight banking transfer locks before popping or resetting routes.

use super::nav_stack::NavStack;

/// Result of attempting a guarded navigation mutation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavGuardOutcome<T> {
    /// Navigation succeeded and returned `T`.
    Allowed(T),
    /// Navigation was blocked by a dirty-state guard reason.
    Blocked(String),
}

/// Optional guard registry attached to [`NavStack`] entry IDs.
#[derive(Debug, Default)]
pub struct NavGuardRegistry {
    guards: std::collections::HashMap<u64, String>,
}

impl NavGuardRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `entry_id` as blocked from leaving with a human-readable `reason`.
    pub fn block(&mut self, entry_id: u64, reason: impl Into<String>) {
        self.guards.insert(entry_id, reason.into());
    }

    /// Clears any leave guard on `entry_id`.
    pub fn allow(&mut self, entry_id: u64) {
        self.guards.remove(&entry_id);
    }

    /// Returns the blocking reason if `entry_id` is currently guarded.
    #[must_use]
    pub fn reason(&self, entry_id: u64) -> Option<&str> {
        self.guards.get(&entry_id).map(String::as_str)
    }

    /// Attempts to pop the top entry of `stack`, returning `Blocked(reason)` if guarded.
    pub fn try_pop<R: Clone + PartialEq>(
        &mut self,
        stack: &mut NavStack<R>,
    ) -> NavGuardOutcome<Option<R>> {
        if let Some(top) = stack.current() {
            if let Some(reason) = self.reason(top.id) {
                return NavGuardOutcome::Blocked(reason.to_string());
            }
            let id = top.id;
            let popped = stack.pop();
            if popped.is_some() {
                self.allow(id);
            }
            return NavGuardOutcome::Allowed(popped);
        }
        NavGuardOutcome::Allowed(None)
    }

    /// Attempts to pop to root, aborting if any entry above root is guarded.
    pub fn try_pop_to_root<R: Clone + PartialEq>(
        &mut self,
        stack: &mut NavStack<R>,
    ) -> NavGuardOutcome<usize> {
        for entry in stack.entries().iter().skip(1).rev() {
            if let Some(reason) = self.reason(entry.id) {
                return NavGuardOutcome::Blocked(reason.to_string());
            }
        }
        let ids: Vec<u64> = stack.entries().iter().skip(1).map(|e| e.id).collect();
        let count = stack.pop_to_root();
        for id in ids {
            self.allow(id);
        }
        NavGuardOutcome::Allowed(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Route {
        Dashboard,
        EditForm,
        Review,
    }

    #[test]
    fn dirty_guard_blocks_pop_and_pop_to_root_until_cleared() {
        let mut stack = NavStack::new(Route::Dashboard);
        let form_id = stack.push(Route::EditForm);
        stack.push(Route::Review);

        let mut guards = NavGuardRegistry::new();
        guards.block(form_id, "Unsaved form changes");

        // Top is Review (unguarded), so popping Review succeeds.
        assert_eq!(guards.try_pop(&mut stack), NavGuardOutcome::Allowed(Some(Route::Review)));

        // Top is now EditForm (guarded), so pop and pop_to_root are both blocked.
        assert_eq!(
            guards.try_pop(&mut stack),
            NavGuardOutcome::Blocked("Unsaved form changes".into())
        );
        assert_eq!(
            guards.try_pop_to_root(&mut stack),
            NavGuardOutcome::Blocked("Unsaved form changes".into())
        );

        guards.allow(form_id);
        assert_eq!(guards.try_pop(&mut stack), NavGuardOutcome::Allowed(Some(Route::EditForm)));
        assert_eq!(stack.current_route(), Some(&Route::Dashboard));
    }
}
