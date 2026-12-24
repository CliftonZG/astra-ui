//! Type-safe navigation router with back/forward history, inspired by Dioxus Router.
//!
//! Keeps route types strongly typed (enums/structs) with zero stringly-typed URL parsing
//! required for native desktop/mobile apps.

/// Strongly typed navigation router with bounded back/forward history.
#[derive(Debug, Clone)]
pub struct Router<R> {
    history: Vec<R>,
    index: usize,
}

impl<R: Clone + PartialEq> Router<R> {
    /// Creates a new router positioned at `initial`.
    #[must_use]
    pub fn new(initial: R) -> Self {
        Self {
            history: vec![initial],
            index: 0,
        }
    }

    /// Returns the active route.
    #[must_use]
    pub fn current(&self) -> &R {
        &self.history[self.index]
    }

    /// Returns the total number of entries in the history stack.
    #[must_use]
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Returns `true` when navigating back is possible.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    /// Returns `true` when navigating forward is possible.
    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.history.len()
    }

    /// Navigates to `route`, truncating any forward history.
    ///
    /// Returns `false` if `route` equals the currently active route (no-op).
    pub fn push(&mut self, route: R) -> bool {
        if self.history[self.index] == route {
            return false;
        }
        self.history.truncate(self.index + 1);
        self.history.push(route);
        self.index += 1;
        true
    }

    /// Replaces the active route without growing the history stack.
    pub fn replace(&mut self, route: R) {
        self.history[self.index] = route;
    }

    /// Steps back one entry in history, returning the new active route if moved.
    pub fn go_back(&mut self) -> Option<&R> {
        if !self.can_go_back() {
            return None;
        }
        self.index -= 1;
        Some(&self.history[self.index])
    }

    /// Steps forward one entry in history, returning the new active route if moved.
    pub fn go_forward(&mut self) -> Option<&R> {
        if !self.can_go_forward() {
            return None;
        }
        self.index += 1;
        Some(&self.history[self.index])
    }

    /// Resets navigation to the root route while discarding all forward entries.
    pub fn pop_to_root(&mut self) -> bool {
        if self.index == 0 && self.history.len() == 1 {
            return false;
        }
        self.history.truncate(1);
        self.index = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum AppRoute {
        Home,
        Settings,
        Item(u32),
    }

    #[test]
    fn router_push_back_forward_truncate_and_replace() {
        let mut r = Router::new(AppRoute::Home);
        assert!(!r.can_go_back());
        assert!(!r.can_go_forward());
        assert!(!r.push(AppRoute::Home));

        assert!(r.push(AppRoute::Settings));
        assert!(r.push(AppRoute::Item(42)));
        assert_eq!(r.current(), &AppRoute::Item(42));
        assert_eq!(r.history_len(), 3);

        assert_eq!(r.go_back(), Some(&AppRoute::Settings));
        assert!(r.can_go_forward());
        assert_eq!(r.go_forward(), Some(&AppRoute::Item(42)));
        assert_eq!(r.go_forward(), None);

        // Navigating after going back truncates forward entries.
        assert_eq!(r.go_back(), Some(&AppRoute::Settings));
        assert!(r.push(AppRoute::Item(7)));
        assert!(!r.can_go_forward());
        assert_eq!(r.history_len(), 3);

        r.replace(AppRoute::Item(99));
        assert_eq!(r.current(), &AppRoute::Item(99));
        assert_eq!(r.history_len(), 3);

        assert!(r.pop_to_root());
        assert_eq!(r.current(), &AppRoute::Home);
        assert_eq!(r.history_len(), 1);
        assert!(!r.pop_to_root());
    }
}
