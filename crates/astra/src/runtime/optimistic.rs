//! Optimistic UI mutation queue with deterministic rollback on server rejection.

/// A pending optimistic mutation identified by monotonic sequence ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingMutation<T> {
    pub id: u64,
    pub payload: T,
}

/// Manages an authoritative `base` state plus zero or more unconfirmed optimistic patches.
#[derive(Debug, Clone)]
pub struct OptimisticQueue<S, P> {
    base: S,
    next_id: u64,
    pending: Vec<PendingMutation<P>>,
}

impl<S, P> OptimisticQueue<S, P> {
    #[must_use]
    pub fn new(base: S) -> Self {
        Self {
            base,
            next_id: 1,
            pending: Vec::new(),
        }
    }

    /// Enqueues a new optimistic patch and returns its unique mutation ID.
    pub fn push(&mut self, payload: P) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.pending.push(PendingMutation { id, payload });
        id
    }

    /// Confirms mutation `id` and replaces the authoritative base snapshot.
    pub fn commit(&mut self, id: u64, confirmed_base: S) {
        self.base = confirmed_base;
        self.pending.retain(|m| m.id != id);
    }

    /// Rejects and rolls back mutation `id`, leaving all other pending patches intact.
    pub fn rollback(&mut self, id: u64) -> Option<P> {
        let pos = self.pending.iter().position(|m| m.id == id)?;
        Some(self.pending.remove(pos).payload)
    }

    /// Computes the effective UI state by replaying all pending patches over `base`.
    #[must_use]
    pub fn effective(&self, apply: impl Fn(&mut S, &P)) -> S
    where
        S: Clone,
    {
        let mut out = self.base.clone();
        for m in &self.pending {
            apply(&mut out, &m.payload);
        }
        out
    }

    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_pending_and_rolls_back_single_rejected_patch() {
        let mut q = OptimisticQueue::new(10i32);
        let a = q.push(5);
        let b = q.push(-2);
        assert_eq!(q.effective(|s, d| *s += *d), 13);

        q.rollback(a);
        assert_eq!(q.effective(|s, d| *s += *d), 8);

        q.commit(b, 8);
        assert_eq!(q.pending_count(), 0);
        assert_eq!(q.effective(|s, d| *s += *d), 8);
    }
}
