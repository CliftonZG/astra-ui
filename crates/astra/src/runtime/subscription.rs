//! Declarative [`SubscriptionManager`] inspired by `iced`'s `Subscription`.
//!
//! Each frame the app declares the set of keyed subscriptions it wants; the manager diffs
//! against the running set, starts new ones with a [`CancelToken`], and cancels removed ones.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Cooperative cancellation flag handed to a subscription's worker.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Keys started/stopped by one [`SubscriptionManager::reconcile`] call.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubscriptionDiff {
    pub started: Vec<String>,
    pub stopped: Vec<String>,
}

/// Tracks running keyed subscriptions and reconciles them against a declared set.
#[derive(Debug, Default)]
pub struct SubscriptionManager {
    active: BTreeMap<String, CancelToken>,
}

impl SubscriptionManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts newly declared keys via `start(key, token)` and cancels keys no longer declared.
    pub fn reconcile(
        &mut self,
        declared: &[&str],
        mut start: impl FnMut(&str, CancelToken),
    ) -> SubscriptionDiff {
        let mut diff = SubscriptionDiff::default();
        let stale: Vec<String> = self
            .active
            .keys()
            .filter(|k| !declared.contains(&k.as_str()))
            .cloned()
            .collect();
        for key in stale {
            if let Some(token) = self.active.remove(&key) {
                token.cancel();
            }
            diff.stopped.push(key);
        }
        for &key in declared {
            if !self.active.contains_key(key) {
                let token = CancelToken::default();
                start(key, token.clone());
                self.active.insert(key.to_string(), token);
                diff.started.push(key.to_string());
            }
        }
        diff
    }

    /// Cancels every running subscription (e.g. on window close).
    pub fn cancel_all(&mut self) {
        for token in self.active.values() {
            token.cancel();
        }
        self.active.clear();
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_starts_new_keeps_existing_and_cancels_removed() {
        let mut mgr = SubscriptionManager::new();
        let mut tokens: Vec<(String, CancelToken)> = Vec::new();

        let d1 = mgr.reconcile(&["tick", "socket"], |k, t| tokens.push((k.to_string(), t)));
        assert_eq!(d1.started, vec!["tick", "socket"]);

        // Unchanged declaration starts nothing.
        let d2 = mgr.reconcile(&["tick", "socket"], |_, _| panic!("must not restart"));
        assert_eq!(d2, SubscriptionDiff::default());

        let d3 = mgr.reconcile(&["tick"], |_, _| {});
        assert_eq!(d3.stopped, vec!["socket"]);
        let socket = tokens
            .iter()
            .find(|(k, _)| k == "socket")
            .map(|(_, t)| t)
            .expect("token");
        assert!(socket.is_cancelled());
        assert!(!tokens[0].1.is_cancelled());

        mgr.cancel_all();
        assert!(tokens[0].1.is_cancelled());
        assert_eq!(mgr.active_count(), 0);
    }
}
