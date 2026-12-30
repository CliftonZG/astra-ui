//! Per-node hover transition state for opt-in `hover_transition(secs)` animations.
//!
//! Zero-cost when `duration_secs <= 0.0` or reduced motion is active: no map entry
//! is retained and [`has_active_hover_transitions`] stays `false` (zero idle wakeups).

use astra_render::ColorRgba;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
struct HoverAnimEntry {
    target: bool,
    from_t: f32,
    start_secs: f32,
    duration_secs: f32,
}

impl HoverAnimEntry {
    fn sample(self, now: f32) -> f32 {
        let target_t = if self.target { 1.0 } else { 0.0 };
        if self.duration_secs <= 0.0 {
            return target_t;
        }
        let elapsed = (now - self.start_secs).max(0.0);
        if elapsed >= self.duration_secs {
            return target_t;
        }
        let u = (elapsed / self.duration_secs).clamp(0.0, 1.0);
        // Smooth cubic ease-out.
        let eased = 1.0 - (1.0 - u).powi(3);
        self.from_t + (target_t - self.from_t) * eased
    }

    fn is_active(self, now: f32) -> bool {
        self.duration_secs > 0.0 && (now - self.start_secs).max(0.0) < self.duration_secs
    }
}

thread_local! {
    static HOVER_ANIMS: RefCell<HashMap<u64, HoverAnimEntry>> = RefCell::new(HashMap::new());
}

/// Swap in a host's transitions only while painting, so equal node IDs in two
/// windows never share a clock. Include one last repaint at the settled value.
#[derive(Default)]
pub(crate) struct HoverTransitions {
    entries: HashMap<u64, HoverAnimEntry>,
    pending: Vec<u64>,
}

impl HoverTransitions {
    pub fn pending(&self) -> &[u64] {
        &self.pending
    }

    pub fn paint<R>(&mut self, f: impl FnOnce() -> R) -> R {
        let saved = HOVER_ANIMS.replace(std::mem::take(&mut self.entries));
        let result = f();
        self.entries = HOVER_ANIMS.replace(saved);
        let (now, reduced) = super::painter::paint_animation_phase();
        self.pending.clear();
        if !reduced {
            self.pending.extend(
                self.entries
                    .iter()
                    .filter_map(|(&id, entry)| entry.is_active(now).then_some(id)),
            );
        }
        result
    }

    pub fn forget(&mut self, id: u64) {
        self.entries.remove(&id);
    }
}

/// Samples the eased hover progress (`0.0..=1.0`) for `node_id`.
///
/// When `duration_secs <= 0.0` or reduced motion is active, snaps immediately and
/// drops any prior transition state so idle frames incur zero extra work.
#[must_use]
pub fn hover_progress(node_id: u64, hovered: bool, duration_secs: f32) -> f32 {
    let (now, reduced) = super::painter::paint_animation_phase();
    if reduced || !duration_secs.is_finite() || duration_secs <= 0.0 {
        HOVER_ANIMS.with(|m| {
            m.borrow_mut().remove(&node_id);
        });
        return if hovered { 1.0 } else { 0.0 };
    }
    HOVER_ANIMS.with(|m| {
        let mut map = m.borrow_mut();
        match map.get_mut(&node_id) {
            Some(entry) => {
                if entry.target != hovered {
                    let cur = entry.sample(now);
                    *entry = HoverAnimEntry {
                        target: hovered,
                        from_t: cur,
                        start_secs: now,
                        duration_secs,
                    };
                }
                let t = entry.sample(now);
                if !hovered && !entry.is_active(now) && t <= 0.0 {
                    map.remove(&node_id);
                    return 0.0;
                }
                t
            }
            None => {
                if !hovered {
                    return 0.0;
                }
                map.insert(
                    node_id,
                    HoverAnimEntry {
                        target: true,
                        from_t: 0.0,
                        start_secs: now,
                        duration_secs,
                    },
                );
                0.0
            }
        }
    })
}

/// Returns `true` if any node has an in-flight hover transition at the current frame time.
#[must_use]
pub fn has_active_hover_transitions() -> bool {
    let (now, reduced) = super::painter::paint_animation_phase();
    if reduced {
        return false;
    }
    HOVER_ANIMS.with(|m| m.borrow().values().any(|e| e.is_active(now)))
}

/// Clears all tracked hover transitions (intended for tests and resets).
pub fn clear_hover_transitions() {
    HOVER_ANIMS.with(|m| m.borrow_mut().clear());
}

/// Perceptually interpolates RGBA colors in Oklab space (including alpha) to avoid muddy midpoints.
#[must_use]
pub fn lerp_color(a: ColorRgba, b: ColorRgba, t: f32) -> ColorRgba {
    astra_render::lerp_oklab(a, b, t)
}

/// Linearly interpolates optional border/background colors, fading alpha when one side is `None`.
#[must_use]
pub fn lerp_opt_color(
    rest: Option<ColorRgba>,
    hover: Option<ColorRgba>,
    t: f32,
) -> Option<ColorRgba> {
    match (rest, hover) {
        (None, None) => None,
        (Some(a), Some(b)) => Some(lerp_color(a, b, t)),
        (Some(a), None) => {
            let c = lerp_color(a, ColorRgba { a: 0.0, ..a }, t);
            (c.a > 1e-4).then_some(c)
        }
        (None, Some(b)) => {
            let c = lerp_color(ColorRgba { a: 0.0, ..b }, b, t);
            (c.a > 1e-4).then_some(c)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::painter::set_paint_animation_phase;

    #[test]
    fn zero_duration_snaps_and_leaves_no_active_transitions() {
        clear_hover_transitions();
        set_paint_animation_phase(1.0, false);
        assert_eq!(hover_progress(999_001, true, 0.0), 1.0);
        assert_eq!(hover_progress(999_001, false, 0.0), 0.0);
        assert!(!has_active_hover_transitions());
    }

    #[test]
    fn hover_transition_eases_and_settles_to_idle() {
        clear_hover_transitions();
        set_paint_animation_phase(0.0, false);
        assert_eq!(hover_progress(999_002, true, 0.2), 0.0);
        assert!(has_active_hover_transitions());

        set_paint_animation_phase(0.1, false);
        let mid = hover_progress(999_002, true, 0.2);
        assert!(mid > 0.5 && mid < 1.0, "expected ease-out midpoint, got {mid}");

        set_paint_animation_phase(0.25, false);
        assert_eq!(hover_progress(999_002, true, 0.2), 1.0);
        assert!(!has_active_hover_transitions());

        // Reverse back to rest and settle cleanly (entry removed).
        assert!(hover_progress(999_002, false, 0.2) > 0.9);
        assert!(has_active_hover_transitions());
        set_paint_animation_phase(0.5, false);
        assert_eq!(hover_progress(999_002, false, 0.2), 0.0);
        assert!(!has_active_hover_transitions());
    }
}
