//! Deterministic key-repeat and long-press alternate-key state machine.
//!
//! Used by on-screen keyboards (Backspace hold-to-repeat, accented character popovers)
//! and hardware keypads. All timing is driven by caller-supplied `now_ms` timestamps so
//! behavior is deterministic under headless testing and frame-rate-independent at runtime.

/// Timing policy for repeatable key presses and long-press alternate popovers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyRepeatConfig {
    /// Delay before the first repeat fires after initial press.
    pub initial_delay_ms: u64,
    /// Interval between consecutive repeats once repeating starts.
    pub repeat_interval_ms: u64,
    /// Accelerated interval applied after holding past `accelerate_after_ms`.
    pub fast_interval_ms: u64,
    /// Hold duration after which repeat switches from `repeat_interval_ms` to `fast_interval_ms`.
    pub accelerate_after_ms: u64,
    /// Hold duration that opens a long-press alternate-character picker.
    pub long_press_ms: u64,
}

impl Default for KeyRepeatConfig {
    fn default() -> Self {
        Self {
            initial_delay_ms: 400,
            repeat_interval_ms: 55,
            fast_interval_ms: 28,
            accelerate_after_ms: 1_800,
            long_press_ms: 450,
        }
    }
}

/// Active held key slot tracked inside [`KeyRepeatController`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeldKey {
    key_id: String,
    pressed_at_ms: u64,
    next_repeat_ms: u64,
    has_alternates: bool,
    long_press_fired: bool,
}

/// Event emitted when polling [`KeyRepeatController::tick`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyHoldEvent {
    /// Fire another repeat press of `key_id` (e.g., Backspace).
    Repeat(String),
    /// Open the long-press alternate-key picker for `key_id`.
    LongPress(String),
}

/// Tracks a held key for auto-repeat acceleration or long-press popover opening.
#[derive(Debug, Clone, Default)]
pub struct KeyRepeatController {
    pub config: KeyRepeatConfig,
    held: Option<HeldKey>,
}

impl KeyRepeatController {
    #[must_use]
    pub fn new(config: KeyRepeatConfig) -> Self {
        Self { config, held: None }
    }

    /// Starts tracking a newly pressed key at `now_ms`.
    pub fn key_down(&mut self, key_id: impl Into<String>, has_alternates: bool, now_ms: u64) {
        self.held = Some(HeldKey {
            key_id: key_id.into(),
            pressed_at_ms: now_ms,
            next_repeat_ms: now_ms.saturating_add(self.config.initial_delay_ms),
            has_alternates,
            long_press_fired: false,
        });
    }

    /// Stops tracking the currently held key if it matches `key_id`.
    pub fn key_up(&mut self, key_id: &str) {
        if self.held.as_ref().is_some_and(|h| h.key_id == key_id) {
            self.held = None;
        }
    }

    /// Cancels any active held key immediately.
    pub fn cancel(&mut self) {
        self.held = None;
    }

    /// Returns whether a long-press popover is currently active for a held key.
    #[must_use]
    pub fn is_long_press_active(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.long_press_fired)
    }

    /// Advances timers to `now_ms` and emits any due repeat or long-press events.
    pub fn tick(&mut self, now_ms: u64) -> Vec<KeyHoldEvent> {
        let mut out = Vec::new();
        let Some(held) = self.held.as_mut() else {
            return out;
        };
        let elapsed = now_ms.saturating_sub(held.pressed_at_ms);

        if held.has_alternates {
            if !held.long_press_fired && elapsed >= self.config.long_press_ms {
                held.long_press_fired = true;
                out.push(KeyHoldEvent::LongPress(held.key_id.clone()));
            }
            return out;
        }

        // Prevent unbounded catch-up bursts if a host frame stalls.
        let mut emitted = 0usize;
        while now_ms >= held.next_repeat_ms && emitted < 8 {
            out.push(KeyHoldEvent::Repeat(held.key_id.clone()));
            let interval = if elapsed >= self.config.accelerate_after_ms {
                self.config.fast_interval_ms
            } else {
                self.config.repeat_interval_ms
            }
            .max(1);
            held.next_repeat_ms = held.next_repeat_ms.saturating_add(interval);
            emitted += 1;
        }
        out
    }
}

/// Horizontal slide-selection state for an open long-press alternate-character popover.
#[derive(Debug, Clone, PartialEq)]
pub struct AltKeyPicker {
    pub options: Vec<char>,
    pub selected_index: usize,
    pub origin_x: f32,
    pub cell_width: f32,
}

impl AltKeyPicker {
    #[must_use]
    pub fn new(options: Vec<char>, origin_x: f32, cell_width: f32) -> Option<Self> {
        if options.is_empty() {
            return None;
        }
        Some(Self {
            options,
            selected_index: 0,
            origin_x,
            cell_width: cell_width.max(1.0),
        })
    }

    /// Updates highlighted alternate based on horizontal finger drag position.
    pub fn update_pointer_x(&mut self, x: f32) {
        let delta = x - self.origin_x;
        let idx = (delta / self.cell_width).floor() as isize;
        let max_idx = self.options.len().saturating_sub(1) as isize;
        self.selected_index = idx.clamp(0, max_idx) as usize;
    }

    /// Returns the currently highlighted alternate character.
    #[must_use]
    pub fn selected_char(&self) -> char {
        self.options[self.selected_index]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backspace_repeats_after_delay_and_accelerates() {
        let mut ctrl = KeyRepeatController::default();
        ctrl.key_down("Backspace", false, 0);
        assert!(ctrl.tick(399).is_empty());
        assert_eq!(ctrl.tick(400), vec![KeyHoldEvent::Repeat("Backspace".into())]);
        assert_eq!(ctrl.tick(455), vec![KeyHoldEvent::Repeat("Backspace".into())]);
        ctrl.key_up("Backspace");
        assert!(ctrl.tick(900).is_empty());
    }

    #[test]
    fn key_with_alternates_fires_long_press_once_and_never_repeats() {
        let mut ctrl = KeyRepeatController::default();
        ctrl.key_down("a", true, 100);
        assert!(ctrl.tick(549).is_empty());
        assert_eq!(ctrl.tick(550), vec![KeyHoldEvent::LongPress("a".into())]);
        assert!(ctrl.is_long_press_active());
        assert!(ctrl.tick(1500).is_empty());
    }

    #[test]
    fn alt_key_picker_tracks_horizontal_drag_and_clamps() {
        let mut picker = AltKeyPicker::new(vec!['à', 'á', 'â', 'ä'], 100.0, 36.0).unwrap();
        picker.update_pointer_x(50.0);
        assert_eq!(picker.selected_char(), 'à');
        picker.update_pointer_x(140.0);
        assert_eq!(picker.selected_char(), 'á');
        picker.update_pointer_x(999.0);
        assert_eq!(picker.selected_char(), 'ä');
    }
}
