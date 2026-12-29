//! Compact ring-buffer time-travel inspector for reproducing elusive UI bugs.

use std::collections::VecDeque;

/// Recorded action and state snapshot at a point in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTravelFrame<S> {
    pub seq: u64,
    pub label: String,
    pub timestamp_ms: u64,
    pub state: S,
}

/// Bounded ring buffer enabling backward/forward scrubbing through recent UI states.
#[derive(Debug, Clone)]
pub struct TimeTravelInspector<S> {
    capacity: usize,
    next_seq: u64,
    cursor: usize,
    frames: VecDeque<TimeTravelFrame<S>>,
}

impl<S: Clone> TimeTravelInspector<S> {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            next_seq: 1,
            cursor: 0,
            frames: VecDeque::new(),
        }
    }

    /// Appends a new snapshot, discarding any redo tail if currently scrubbed backward.
    pub fn record(&mut self, label: impl Into<String>, timestamp_ms: u64, state: S) {
        if !self.frames.is_empty() && self.cursor + 1 < self.frames.len() {
            self.frames.truncate(self.cursor + 1);
        }
        if self.frames.len() == self.capacity {
            self.frames.pop_front();
        }
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.frames.push_back(TimeTravelFrame {
            seq,
            label: label.into(),
            timestamp_ms,
            state,
        });
        self.cursor = self.frames.len().saturating_sub(1);
    }

    /// Steps backward one frame and returns it.
    pub fn step_back(&mut self) -> Option<&TimeTravelFrame<S>> {
        if self.frames.is_empty() {
            return None;
        }
        self.cursor = self.cursor.saturating_sub(1);
        self.frames.get(self.cursor)
    }

    /// Steps forward one frame and returns it.
    pub fn step_forward(&mut self) -> Option<&TimeTravelFrame<S>> {
        if self.frames.is_empty() {
            return None;
        }
        if self.cursor + 1 < self.frames.len() {
            self.cursor += 1;
        }
        self.frames.get(self.cursor)
    }

    /// Returns the currently selected frame.
    #[must_use]
    pub fn current(&self) -> Option<&TimeTravelFrame<S>> {
        self.frames.get(self.cursor)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_back_forward_and_truncates_on_branch() {
        let mut tt = TimeTravelInspector::new(3);
        tt.record("init", 0, 0);
        tt.record("inc", 10, 1);
        tt.record("inc", 20, 2);
        assert_eq!(tt.step_back().unwrap().state, 1);
        assert_eq!(tt.step_back().unwrap().state, 0);
        assert_eq!(tt.step_forward().unwrap().state, 1);
        tt.record("branch", 30, 99);
        assert_eq!(tt.len(), 3);
        assert_eq!(tt.current().unwrap().state, 99);
    }
}
