//! Offline-first request outbox with bounded exponential backoff scheduling.

/// Queued outbound operation awaiting network connectivity or retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxItem<T> {
    pub id: u64,
    pub payload: T,
    pub attempts: u32,
    pub next_retry_ms: u64,
}

/// Manages retryable offline actions with exponential backoff and a max-attempt cap.
#[derive(Debug, Clone)]
pub struct OfflineOutbox<T> {
    base_backoff_ms: u64,
    max_backoff_ms: u64,
    max_attempts: u32,
    next_id: u64,
    items: Vec<OutboxItem<T>>,
}

impl<T> OfflineOutbox<T> {
    #[must_use]
    pub fn new(base_backoff_ms: u64, max_backoff_ms: u64, max_attempts: u32) -> Self {
        Self {
            base_backoff_ms: base_backoff_ms.max(1),
            max_backoff_ms: max_backoff_ms.max(base_backoff_ms.max(1)),
            max_attempts: max_attempts.max(1),
            next_id: 1,
            items: Vec::new(),
        }
    }

    pub fn enqueue(&mut self, payload: T, now_ms: u64) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.items.push(OutboxItem {
            id,
            payload,
            attempts: 0,
            next_retry_ms: now_ms,
        });
        id
    }

    /// Returns IDs of items ready to attempt at `now_ms`.
    #[must_use]
    pub fn due_ids(&self, now_ms: u64) -> Vec<u64> {
        self.items
            .iter()
            .filter(|it| it.next_retry_ms <= now_ms)
            .map(|it| it.id)
            .collect()
    }

    /// Marks item `id` delivered and removes it from the outbox.
    pub fn mark_sent(&mut self, id: u64) {
        self.items.retain(|it| it.id != id);
    }

    /// Records a failed attempt; returns `Some(payload)` if permanently dropped after max attempts.
    pub fn mark_failed(&mut self, id: u64, now_ms: u64) -> Option<T> {
        let pos = self.items.iter().position(|it| it.id == id)?;
        let attempts = self.items[pos].attempts.saturating_add(1);
        if attempts >= self.max_attempts {
            return Some(self.items.remove(pos).payload);
        }
        let mult = 1u64.checked_shl(attempts.saturating_sub(1)).unwrap_or(u64::MAX);
        let delay = self
            .base_backoff_ms
            .saturating_mul(mult)
            .min(self.max_backoff_ms);
        self.items[pos].attempts = attempts;
        self.items[pos].next_retry_ms = now_ms.saturating_add(delay);
        None
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backs_off_exponentially_and_drops_at_max_attempts() {
        let mut box_q = OfflineOutbox::new(100, 350, 3);
        let id = box_q.enqueue("transfer", 0);
        assert_eq!(box_q.due_ids(0), vec![id]);
        assert!(box_q.mark_failed(id, 0).is_none());
        assert!(box_q.due_ids(99).is_empty());
        assert_eq!(box_q.due_ids(100), vec![id]);
        assert!(box_q.mark_failed(id, 100).is_none());
        assert_eq!(box_q.due_ids(300), vec![id]);
        assert_eq!(box_q.mark_failed(id, 300), Some("transfer"));
        assert!(box_q.is_empty());
    }
}
