//! Event-loop-friendly UI timer scheduler inspired by Slint's `timers.rs`.
//!
//! Computes exact [`Instant`] wake deadlines (`next_deadline`) so host loops sleep via
//! `ControlFlow::WaitUntil` and keep idle CPU usage at `0.0%`.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Unique timer handle returned by [`TimerScheduler::start`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimerId(pub u64);

/// Repeat behavior of a scheduled timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerMode {
    SingleShot,
    Repeated,
}

type TimerCallback = Box<dyn FnMut() + Send>;

struct TimerEntry {
    mode: TimerMode,
    interval: Duration,
    next_fire: Instant,
    running: bool,
    callback: TimerCallback,
}

/// Deterministic scheduler managing one-shot and repeating UI timers.
#[derive(Default)]
pub struct TimerScheduler {
    next_id: u64,
    entries: BTreeMap<TimerId, TimerEntry>,
}

impl TimerScheduler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new timer firing after `interval` from `now`.
    pub fn start(
        &mut self,
        mode: TimerMode,
        interval: Duration,
        now: Instant,
        callback: impl FnMut() + Send + 'static,
    ) -> TimerId {
        self.next_id = self.next_id.saturating_add(1);
        let id = TimerId(self.next_id);
        self.entries.insert(
            id,
            TimerEntry {
                mode,
                interval: interval.max(Duration::from_millis(1)),
                next_fire: now + interval.max(Duration::from_millis(1)),
                running: true,
                callback: Box::new(callback),
            },
        );
        id
    }

    /// Stops a timer without removing its definition (can be resumed via [`Self::restart`]).
    pub fn stop(&mut self, id: TimerId) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.running = false;
        }
    }

    /// Restarts an existing timer relative to `now`.
    pub fn restart(&mut self, id: TimerId, now: Instant) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.running = true;
            entry.next_fire = now + entry.interval;
        }
    }

    /// Removes a timer completely.
    pub fn cancel(&mut self, id: TimerId) -> bool {
        self.entries.remove(&id).is_some()
    }

    /// Returns the earliest deadline across all active timers (for `ControlFlow::WaitUntil`).
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.entries
            .values()
            .filter(|e| e.running)
            .map(|e| e.next_fire)
            .min()
    }

    /// Fires every timer due at or before `now` and returns the number of callbacks executed.
    pub fn poll_due(&mut self, now: Instant) -> usize {
        let due_ids: Vec<TimerId> = self
            .entries
            .iter()
            .filter(|(_, e)| e.running && e.next_fire <= now)
            .map(|(&id, _)| id)
            .collect();

        let mut fired = 0usize;
        let mut to_remove = Vec::new();
        for id in due_ids {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            (entry.callback)();
            fired += 1;
            match entry.mode {
                TimerMode::SingleShot => to_remove.push(id),
                TimerMode::Repeated => {
                    entry.next_fire = now + entry.interval;
                }
            }
        }
        for id in to_remove {
            self.entries.remove(&id);
        }
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn single_shot_and_repeated_timers_fire_and_compute_next_deadline() {
        let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let mut sched = TimerScheduler::new();
        let t0 = Instant::now();

        let l1 = Arc::clone(&log);
        let one_shot = sched.start(
            TimerMode::SingleShot,
            Duration::from_millis(50),
            t0,
            move || {
                l1.lock().expect("lock").push("once");
            },
        );
        let l2 = Arc::clone(&log);
        let rep = sched.start(
            TimerMode::Repeated,
            Duration::from_millis(100),
            t0,
            move || {
                l2.lock().expect("lock").push("tick");
            },
        );

        assert_eq!(sched.next_deadline(), Some(t0 + Duration::from_millis(50)));
        assert_eq!(sched.poll_due(t0 + Duration::from_millis(40)), 0);
        assert_eq!(sched.poll_due(t0 + Duration::from_millis(50)), 1);
        assert_eq!(sched.next_deadline(), Some(t0 + Duration::from_millis(100)));
        assert_eq!(sched.poll_due(t0 + Duration::from_millis(100)), 1);
        assert_eq!(sched.next_deadline(), Some(t0 + Duration::from_millis(200)));

        sched.stop(rep);
        assert_eq!(sched.next_deadline(), None);
        assert!(!sched.cancel(one_shot)); // already auto-removed after firing
        assert_eq!(*log.lock().expect("lock"), vec!["once", "tick"]);
    }
}
