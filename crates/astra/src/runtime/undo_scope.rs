//! Gmail-style soft-delete "Undo Toast" staging buffer.
//!
//! Replaces annoying "Are you sure?" confirmation dialogs with instant optimistic removal
//! plus a timed grace window where the user can click Undo to restore the item cleanly.

/// Item staged for final deletion after its undo window expires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedDelete<T> {
    pub id: u64,
    pub item: T,
    pub expires_at_ms: u64,
}

/// Manages optimistic soft-deletions with reversible undo windows.
#[derive(Debug, Clone)]
pub struct UndoDeleteQueue<T> {
    grace_ms: u64,
    next_id: u64,
    staged: Vec<StagedDelete<T>>,
}

impl<T> UndoDeleteQueue<T> {
    #[must_use]
    pub fn new(grace_ms: u64) -> Self {
        Self {
            grace_ms: grace_ms.max(1),
            next_id: 1,
            staged: Vec::new(),
        }
    }

    /// Stages `item` for deletion, returning the ticket ID for a future `undo`.
    pub fn stage(&mut self, item: T, now_ms: u64) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.staged.push(StagedDelete {
            id,
            item,
            expires_at_ms: now_ms.saturating_add(self.grace_ms),
        });
        id
    }

    /// Cancels a pending deletion and returns the restored item if still inside the grace window.
    pub fn undo(&mut self, id: u64) -> Option<T> {
        let pos = self.staged.iter().position(|s| s.id == id)?;
        Some(self.staged.remove(pos).item)
    }

    /// Flushes and returns all items whose grace window has expired at `now_ms`.
    pub fn flush_expired(&mut self, now_ms: u64) -> Vec<T> {
        let mut expired = Vec::new();
        let mut keep = Vec::with_capacity(self.staged.len());
        for entry in self.staged.drain(..) {
            if now_ms >= entry.expires_at_ms {
                expired.push(entry.item);
            } else {
                keep.push(entry);
            }
        }
        self.staged = keep;
        expired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_before_expiry_and_commits_after() {
        let mut q = UndoDeleteQueue::new(5_000);
        let a = q.stage("email_1", 0);
        let _b = q.stage("email_2", 1_000);
        assert_eq!(q.undo(a), Some("email_1"));
        assert!(q.flush_expired(5_999).is_empty());
        assert_eq!(q.flush_expired(6_000), vec!["email_2"]);
    }
}
