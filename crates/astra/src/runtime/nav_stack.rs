//! Direct-manipulation typed navigation back stack with per-entry scoped state.
//!
//! Designed for Compose Navigation 3-style state-owned routing and real-world flows
//! such as banking apps (atomic auth resets, transfer receipt replacement, deep links,
//! and automatic disposal of popped entry state).

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::ops::RangeBounds;

/// Direction/kind of the most recent navigation mutation (for enter/exit animations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTransition {
    None,
    Push,
    Pop,
    Replace,
    Reset,
    DeepLink,
}

/// Unique back-stack entry pairing a monotonic entry ID with a typed route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavEntry<R> {
    pub id: u64,
    pub route: R,
}

type EntryStateMap = HashMap<TypeId, Box<dyn Any>>;

/// Strongly typed, directly manipulable navigation back stack with per-entry state disposal.
pub struct NavStack<R> {
    entries: Vec<NavEntry<R>>,
    state: HashMap<u64, EntryStateMap>,
    next_id: u64,
    last_transition: NavTransition,
}

impl<R: Clone + PartialEq> NavStack<R> {
    /// Creates a new back stack containing a single `root` entry.
    #[must_use]
    pub fn new(root: R) -> Self {
        let mut stack = Self {
            entries: Vec::new(),
            state: HashMap::new(),
            next_id: 1,
            last_transition: NavTransition::None,
        };
        let entry = stack.alloc_entry(root);
        stack.entries.push(entry);
        stack
    }

    /// Creates a back stack from an ordered deep-link route list (root first, top last).
    ///
    /// Returns `None` if `routes` is empty.
    #[must_use]
    pub fn from_deep_link(routes: impl IntoIterator<Item = R>) -> Option<Self> {
        let list: Vec<R> = routes.into_iter().collect();
        if list.is_empty() {
            return None;
        }
        let mut stack = Self {
            entries: Vec::with_capacity(list.len()),
            state: HashMap::new(),
            next_id: 1,
            last_transition: NavTransition::DeepLink,
        };
        for route in list {
            let entry = stack.alloc_entry(route);
            stack.entries.push(entry);
        }
        Some(stack)
    }

    fn alloc_entry(&mut self, route: R) -> NavEntry<R> {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        NavEntry { id, route }
    }

    fn dispose_id(&mut self, id: u64) {
        self.state.remove(&id);
    }

    /// Returns the currently active (top) entry.
    #[must_use]
    pub fn current(&self) -> Option<&NavEntry<R>> {
        self.entries.last()
    }

    /// Returns the currently active (top) route.
    #[must_use]
    pub fn current_route(&self) -> Option<&R> {
        self.entries.last().map(|e| &e.route)
    }

    /// Returns all entries from root (`[0]`) to top (`[len - 1]`).
    #[must_use]
    pub fn entries(&self) -> &[NavEntry<R>] {
        &self.entries
    }

    /// Returns the number of entries on the stack.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the stack has no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns `true` when popping would still leave a root entry behind.
    #[must_use]
    pub fn can_pop(&self) -> bool {
        self.entries.len() > 1
    }

    /// Returns the transition kind of the most recent mutation.
    #[must_use]
    pub fn last_transition(&self) -> NavTransition {
        self.last_transition
    }

    /// Stores a typed scoped value attached to the given `entry_id` (dropped on pop/remove).
    ///
    /// Returns `false` if `entry_id` is not currently on the stack.
    pub fn set_entry_state<T: Any>(&mut self, entry_id: u64, value: T) -> bool {
        if !self.entries.iter().any(|e| e.id == entry_id) {
            return false;
        }
        self.state
            .entry(entry_id)
            .or_default()
            .insert(TypeId::of::<T>(), Box::new(value));
        true
    }

    /// Reads a typed scoped value attached to `entry_id`.
    #[must_use]
    pub fn get_entry_state<T: Any>(&self, entry_id: u64) -> Option<&T> {
        self.state
            .get(&entry_id)
            .and_then(|m| m.get(&TypeId::of::<T>()))
            .and_then(|b| b.downcast_ref::<T>())
    }

    /// Pushes a new entry onto the top of the stack.
    pub fn push(&mut self, route: R) -> u64 {
        let entry = self.alloc_entry(route);
        let id = entry.id;
        self.entries.push(entry);
        self.last_transition = NavTransition::Push;
        id
    }

    /// Pushes `route` only if it differs from the current top route (prevents double-tap dupes).
    pub fn push_single_top(&mut self, route: R) -> Option<u64> {
        if self.current_route() == Some(&route) {
            return None;
        }
        Some(self.push(route))
    }

    /// Pops the top entry while preserving the root entry, disposing its scoped state.
    pub fn pop(&mut self) -> Option<R> {
        if self.entries.len() <= 1 {
            return None;
        }
        let popped = self.entries.pop()?;
        self.dispose_id(popped.id);
        self.last_transition = NavTransition::Pop;
        Some(popped.route)
    }

    /// Pops up to `count` entries while preserving the root entry.
    pub fn pop_n(&mut self, count: usize) -> Vec<R> {
        let max_pop = self.entries.len().saturating_sub(1);
        let to_pop = count.min(max_pop);
        let mut removed = Vec::with_capacity(to_pop);
        for _ in 0..to_pop {
            if let Some(entry) = self.entries.pop() {
                self.dispose_id(entry.id);
                removed.push(entry.route);
            }
        }
        if !removed.is_empty() {
            self.last_transition = NavTransition::Pop;
        }
        removed
    }

    /// Pops everything above the root entry and disposes all popped entry state.
    pub fn pop_to_root(&mut self) -> usize {
        if self.entries.len() <= 1 {
            return 0;
        }
        let popped: Vec<_> = self.entries.drain(1..).collect();
        let count = popped.len();
        for entry in popped {
            self.dispose_id(entry.id);
        }
        self.last_transition = NavTransition::Pop;
        count
    }

    /// Pops entries from the top until the first matching entry (searching top-down).
    ///
    /// When `inclusive` is `true`, the matching entry is also removed (unless doing so
    /// would empty the entire stack; in that case the root entry is kept).
    /// Returns the number of entries removed.
    pub fn pop_up_to(&mut self, predicate: impl Fn(&R) -> bool, inclusive: bool) -> usize {
        let Some(pos) = self.entries.iter().rposition(|e| predicate(&e.route)) else {
            return 0;
        };
        let keep_len = if inclusive { pos } else { pos + 1 };
        let keep_len = keep_len.max(1).min(self.entries.len());
        if keep_len == self.entries.len() {
            return 0;
        }
        let popped: Vec<_> = self.entries.drain(keep_len..).collect();
        let count = popped.len();
        for entry in popped {
            self.dispose_id(entry.id);
        }
        self.last_transition = NavTransition::Pop;
        count
    }

    /// Atomically pops back to the matching entry and pushes `next_route`
    /// (ideal for banking flows: collapsing `Transfer -> Review -> Confirm` into `Receipt`).
    pub fn pop_up_to_and_push(
        &mut self,
        predicate: impl Fn(&R) -> bool,
        inclusive: bool,
        next_route: R,
    ) -> u64 {
        if let Some(pos) = self.entries.iter().rposition(|e| predicate(&e.route)) {
            let keep_len = if inclusive { pos } else { pos + 1 };
            let popped: Vec<_> = self.entries.drain(keep_len..).collect();
            for entry in popped {
                self.dispose_id(entry.id);
            }
        }
        let entry = self.alloc_entry(next_route);
        let id = entry.id;
        self.entries.push(entry);
        self.last_transition = NavTransition::Replace;
        id
    }

    /// Replaces the top entry in place and disposes the old top's scoped state.
    pub fn replace_top(&mut self, route: R) -> u64 {
        if let Some(old) = self.entries.pop() {
            self.dispose_id(old.id);
        }
        let entry = self.alloc_entry(route);
        let id = entry.id;
        self.entries.push(entry);
        self.last_transition = NavTransition::Replace;
        id
    }

    /// Clears the entire back stack and starts fresh at `root`
    /// (e.g. after Login + OTP so Back cannot return to authentication screens).
    pub fn reset(&mut self, root: R) -> u64 {
        let old = std::mem::take(&mut self.entries);
        for entry in old {
            self.dispose_id(entry.id);
        }
        let entry = self.alloc_entry(root);
        let id = entry.id;
        self.entries.push(entry);
        self.last_transition = NavTransition::Reset;
        id
    }

    /// Replaces the entire back stack with `routes` (ignores empty input).
    pub fn replace_all(&mut self, routes: impl IntoIterator<Item = R>) -> bool {
        let list: Vec<R> = routes.into_iter().collect();
        if list.is_empty() {
            return false;
        }
        let old = std::mem::take(&mut self.entries);
        for entry in old {
            self.dispose_id(entry.id);
        }
        for route in list {
            let entry = self.alloc_entry(route);
            self.entries.push(entry);
        }
        self.last_transition = NavTransition::DeepLink;
        true
    }

    /// Surgically replaces a range of entries with new routes, disposing removed entry state.
    pub fn splice(
        &mut self,
        range: impl RangeBounds<usize>,
        replacements: impl IntoIterator<Item = R>,
    ) {
        let new_entries: Vec<NavEntry<R>> = replacements
            .into_iter()
            .map(|r| self.alloc_entry(r))
            .collect();
        let removed: Vec<NavEntry<R>> = self.entries.splice(range, new_entries).collect();
        for entry in removed {
            self.dispose_id(entry.id);
        }
        self.last_transition = NavTransition::Replace;
    }

    /// Removes the entry at `index` (when doing so keeps at least one entry) and disposes its state.
    pub fn remove_at(&mut self, index: usize) -> Option<R> {
        if self.entries.len() <= 1 || index >= self.entries.len() {
            return None;
        }
        let removed = self.entries.remove(index);
        self.dispose_id(removed.id);
        Some(removed.route)
    }

    /// Moves the topmost entry matching `predicate` to the top of the stack (preserving its state).
    pub fn move_to_top(&mut self, predicate: impl Fn(&R) -> bool) -> bool {
        let Some(pos) = self.entries.iter().rposition(|e| predicate(&e.route)) else {
            return false;
        };
        if pos + 1 == self.entries.len() {
            return false;
        }
        let entry = self.entries.remove(pos);
        self.entries.push(entry);
        self.last_transition = NavTransition::Push;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum BankRoute {
        Login,
        Otp,
        Dashboard,
        Transfer,
        Review,
        Confirm,
        Receipt(u32),
        Settings,
    }

    #[test]
    fn banking_auth_reset_blocks_back_to_login() {
        let mut nav = NavStack::new(BankRoute::Login);
        let login_id = nav.current().unwrap().id;
        assert!(nav.set_entry_state(login_id, "draft_user".to_string()));
        nav.push(BankRoute::Otp);
        assert_eq!(nav.len(), 2);

        // Auth succeeded: wipe auth history completely.
        nav.reset(BankRoute::Dashboard);
        assert_eq!(nav.len(), 1);
        assert_eq!(nav.current_route(), Some(&BankRoute::Dashboard));
        assert_eq!(nav.last_transition(), NavTransition::Reset);
        assert!(!nav.can_pop());
        assert_eq!(nav.pop(), None);
        assert_eq!(nav.get_entry_state::<String>(login_id), None);
    }

    #[test]
    fn banking_transfer_collapses_intermediate_steps_into_receipt() {
        let mut nav = NavStack::new(BankRoute::Dashboard);
        let transfer_id = nav.push(BankRoute::Transfer);
        nav.set_entry_state(transfer_id, 250_u32);
        nav.push(BankRoute::Review);
        nav.push(BankRoute::Confirm);
        assert_eq!(nav.len(), 4);

        // Transfer complete: pop Transfer/Review/Confirm and push Receipt atomically.
        nav.pop_up_to_and_push(|r| *r == BankRoute::Dashboard, false, BankRoute::Receipt(99));
        let routes: Vec<_> = nav.entries().iter().map(|e| e.route.clone()).collect();
        assert_eq!(routes, vec![BankRoute::Dashboard, BankRoute::Receipt(99)]);
        assert_eq!(nav.get_entry_state::<u32>(transfer_id), None);

        // Pressing Back from Receipt goes straight to Dashboard.
        assert_eq!(nav.pop(), Some(BankRoute::Receipt(99)));
        assert_eq!(nav.current_route(), Some(&BankRoute::Dashboard));
    }

    #[test]
    fn deep_link_single_top_splice_and_move_to_top() {
        let mut nav = NavStack::from_deep_link([
            BankRoute::Dashboard,
            BankRoute::Settings,
            BankRoute::Transfer,
        ])
        .unwrap();
        assert_eq!(nav.last_transition(), NavTransition::DeepLink);
        assert_eq!(nav.push_single_top(BankRoute::Transfer), None);

        assert!(nav.move_to_top(|r| *r == BankRoute::Settings));
        assert_eq!(nav.current_route(), Some(&BankRoute::Settings));

        nav.splice(1..3, [BankRoute::Receipt(7)]);
        let routes: Vec<_> = nav.entries().iter().map(|e| e.route.clone()).collect();
        assert_eq!(routes, vec![BankRoute::Dashboard, BankRoute::Receipt(7)]);
    }
}
