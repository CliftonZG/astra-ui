//! Channel-scoped shared state inspired by Freya's `freya-radio`.
//!
//! A [`RadioStation`] owns one value. Writers name the channels they touch; a
//! [`RadioListener`] on a channel only reports a change when one of *its* channels was written.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// Shared value with per-channel change versions (single-threaded, like the rest of the UI state).
pub struct RadioStation<T> {
    value: Rc<RefCell<T>>,
    channels: Rc<RefCell<BTreeMap<String, u64>>>,
}

impl<T> Clone for RadioStation<T> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
            channels: Rc::clone(&self.channels),
        }
    }
}

impl<T> RadioStation<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        Self {
            value: Rc::new(RefCell::new(value)),
            channels: Rc::new(RefCell::new(BTreeMap::new())),
        }
    }

    /// Reads the value without notifying anyone.
    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.value.borrow())
    }

    /// Mutates the value, then bumps every named channel.
    pub fn write(&self, channels: &[&str], f: impl FnOnce(&mut T)) {
        f(&mut self.value.borrow_mut());
        let mut versions = self.channels.borrow_mut();
        for ch in channels {
            let v = versions.entry((*ch).to_string()).or_insert(0);
            *v = v.saturating_add(1);
        }
    }

    /// Creates a listener that starts "caught up" with `channel`.
    #[must_use]
    pub fn listener(&self, channel: &str) -> RadioListener {
        let seen = self.channels.borrow().get(channel).copied().unwrap_or(0);
        RadioListener {
            channels: Rc::clone(&self.channels),
            channel: channel.to_string(),
            seen,
        }
    }
}

/// Observes a single channel of a [`RadioStation`].
pub struct RadioListener {
    channels: Rc<RefCell<BTreeMap<String, u64>>>,
    channel: String,
    seen: u64,
}

impl RadioListener {
    /// `true` once per write to this listener's channel since the last poll.
    pub fn poll_changed(&mut self) -> bool {
        let current = self
            .channels
            .borrow()
            .get(&self.channel)
            .copied()
            .unwrap_or(0);
        let changed = current != self.seen;
        self.seen = current;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct App {
        theme: String,
        unread: u32,
    }

    #[test]
    fn listeners_only_wake_for_their_own_channels() {
        let radio = RadioStation::new(App::default());
        let mut theme = radio.listener("theme");
        let mut badge = radio.listener("badge");

        radio.write(&["badge"], |a| a.unread = 3);
        assert!(!theme.poll_changed());
        assert!(badge.poll_changed());
        assert!(!badge.poll_changed(), "consumed until the next write");

        radio.write(&["theme", "badge"], |a| a.theme = "dark".into());
        assert!(theme.poll_changed() && badge.poll_changed());
        assert_eq!(
            radio.read(|a| (a.theme.clone(), a.unread)),
            ("dark".to_string(), 3)
        );

        // A listener created later starts caught up.
        let mut late = radio.listener("theme");
        assert!(!late.poll_changed());
        let other = radio.clone();
        other.write(&["theme"], |a| a.theme = "light".into());
        assert!(late.poll_changed());
    }
}
