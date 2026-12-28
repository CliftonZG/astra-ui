//! Declarative `nav_host` view wrapper connecting [`NavStack`] to keyed lifetimes
//! and directional [`NavTransition`] motion.

use crate::prelude::*;
use crate::runtime::nav_stack::{NavEntry, NavStack, NavTransition};

/// Computes `(offset_x_px, opacity)` for the incoming route at normalized `progress` (`0.0..=1.0`).
///
/// Honors `reduced_motion` by snapping immediately to `(0.0, 1.0)`.
#[must_use]
pub fn nav_transition_offset_and_opacity(
    kind: NavTransition,
    progress: f32,
    width_px: f32,
    reduced_motion: bool,
) -> (f32, f32) {
    if reduced_motion || kind == NavTransition::None {
        return (0.0, 1.0);
    }
    let t = progress.clamp(0.0, 1.0);
    // Smooth cubic ease-out.
    let eased = 1.0 - (1.0 - t).powi(3);
    let slide = width_px.max(0.0) * (1.0 - eased);
    match kind {
        NavTransition::None => (0.0, 1.0),
        NavTransition::Push => (slide, eased),
        NavTransition::Pop => (-slide * 0.45, 0.35 + 0.65 * eased),
        NavTransition::Replace => (slide * 0.25, eased),
        NavTransition::Reset | NavTransition::DeepLink => (0.0, eased),
    }
}

/// Renders the active top entry of `stack` keyed by its unique [`NavEntry::id`],
/// applying directional enter motion derived from [`NavStack::last_transition`].
///
/// Because each entry carries a monotonic ID key, pushing the same route enum variant
/// twice never collides in retained focus, scroll, or text-field state.
pub fn nav_host<R, V>(
    stack: &NavStack<R>,
    progress: f32,
    width_px: f32,
    reduced_motion: bool,
    builder: impl FnOnce(&NavEntry<R>) -> V,
) -> impl View
where
    R: Clone + PartialEq + 'static,
    V: View + 'static,
{
    let entry = stack.current();
    let (offset_x, opacity) = nav_transition_offset_and_opacity(
        stack.last_transition(),
        progress,
        width_px,
        reduced_motion,
    );
    let view = match entry {
        Some(e) => {
            let key = format!("nav_entry_{}", e.id);
            zstack().push(builder(e)).key(key)
        }
        None => zstack().key("nav_entry_empty"),
    };
    let shifted = if offset_x > 0.0 {
        view.pad_start(offset_x)
    } else {
        view.pad_start(0.0)
    };
    shifted.opacity(opacity)
}

/// Shorthand for rendering the active [`NavStack`] entry in its settled resting state.
pub fn nav_host_settled<R, V>(
    stack: &NavStack<R>,
    builder: impl FnOnce(&NavEntry<R>) -> V,
) -> impl View
where
    R: Clone + PartialEq + 'static,
    V: View + 'static,
{
    nav_host(stack, 1.0, 0.0, true, builder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Route {
        Home,
        Detail(u32),
    }

    #[test]
    fn nav_transition_offsets_match_direction_and_respect_reduced_motion() {
        let (px_push, op_push) =
            nav_transition_offset_and_opacity(NavTransition::Push, 0.0, 320.0, false);
        assert_eq!(px_push, 320.0);
        assert_eq!(op_push, 0.0);

        let (px_pop, op_pop) =
            nav_transition_offset_and_opacity(NavTransition::Pop, 0.0, 320.0, false);
        assert!(px_pop < 0.0);
        assert!(op_pop > 0.0 && op_pop < 1.0);

        let (px_reset, op_reset) =
            nav_transition_offset_and_opacity(NavTransition::Reset, 0.5, 320.0, false);
        assert_eq!(px_reset, 0.0);
        assert!(op_reset > 0.5 && op_reset < 1.0);

        assert_eq!(
            nav_transition_offset_and_opacity(NavTransition::Push, 0.0, 320.0, true),
            (0.0, 1.0)
        );
    }

    #[test]
    fn nav_host_keys_entries_by_unique_monotonic_id() {
        let mut stack = NavStack::new(Route::Home);
        let id1 = stack.push(Route::Detail(1));
        let id2 = stack.push(Route::Detail(1));
        assert_ne!(id1, id2);

        let mut t1 = astra_widgets::WidgetTree::new();
        t1.mount(nav_host_settled(&stack, |e| text(format!("{:?}", e.route))));
        let key_top = t1.root().unwrap().modifiers.key.clone().unwrap();
        assert_eq!(key_top, format!("nav_entry_{id2}"));

        stack.pop();
        let mut t2 = astra_widgets::WidgetTree::new();
        t2.mount(nav_host_settled(&stack, |e| text(format!("{:?}", e.route))));
        let key_prev = t2.root().unwrap().modifiers.key.clone().unwrap();
        assert_eq!(key_prev, format!("nav_entry_{id1}"));
    }
}
