//! Timestamp-driven debounce and throttle primitives for reactive UI events.

/// Delays committing rapid updates until `delay_ms` has elapsed with no new input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Debouncer<T> {
    delay_ms: u64,
    pending: Option<(T, u64)>,
}

impl<T> Debouncer<T> {
    #[must_use]
    pub const fn new(delay_ms: u64) -> Self {
        Self {
            delay_ms,
            pending: None,
        }
    }

    /// Schedules `value` to fire at `now_ms + delay_ms`, replacing any earlier pending value.
    pub fn push(&mut self, value: T, now_ms: u64) {
        self.pending = Some((value, now_ms.saturating_add(self.delay_ms)));
    }

    /// Returns the pending value if its deadline has elapsed at `now_ms`.
    pub fn poll(&mut self, now_ms: u64) -> Option<T> {
        let ready = self.pending.as_ref().is_some_and(|(_, due)| now_ms >= *due);
        if ready {
            self.pending.take().map(|(v, _)| v)
        } else {
            None
        }
    }

    /// Discards any pending value.
    pub fn clear(&mut self) {
        self.pending = None;
    }
}

/// Limits execution to at most once every `interval_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throttler {
    interval_ms: u64,
    last_emit_ms: Option<u64>,
}

impl Throttler {
    #[must_use]
    pub const fn new(interval_ms: u64) -> Self {
        Self {
            interval_ms,
            last_emit_ms: None,
        }
    }

    /// Returns `true` if enough time has passed since the last allowed emit.
    pub fn allow(&mut self, now_ms: u64) -> bool {
        let ok = self
            .last_emit_ms
            .is_none_or(|prev| now_ms.saturating_sub(prev) >= self.interval_ms);
        if ok {
            self.last_emit_ms = Some(now_ms);
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounce_coalesces_and_throttle_rate_limits() {
        let mut deb = Debouncer::new(150);
        deb.push("a", 0);
        deb.push("ab", 100);
        assert_eq!(deb.poll(200), None);
        assert_eq!(deb.poll(250), Some("ab"));

        let mut thr = Throttler::new(100);
        assert!(thr.allow(0));
        assert!(!thr.allow(50));
        assert!(thr.allow(100));
    }
}
