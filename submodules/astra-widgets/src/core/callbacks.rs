//! Thread-local registry for typed `on_click(|| ...)` and `on_slider_change(|v| ...)` closures.
//!
//! Handlers are keyed by `(callsite_hash, occurrence_index)` using `#[track_caller]`, so
//! mounting or unmounting conditional siblings above a slider mid-drag never shifts its ID.
//!
//! Keeps [`crate::ViewModifier`] `Clone + PartialEq + Serialize + Deserialize` while letting
//! human and AI callers write direct closure handlers without magic action-ID strings.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::panic::Location;

const CB_PREFIX: &str = "__astra_cb_";
const SLIDER_PREFIX: &str = "__astra_slider_";

type ClickHandler = Box<dyn FnMut() + 'static>;
type SliderHandler = Box<dyn FnMut(f32) + 'static>;
type HandlerKey = (u64, u32);

struct Registry {
    callsite_counts: HashMap<u64, u32>,
    handlers: HashMap<HandlerKey, ClickHandler>,
    sliders: HashMap<HandlerKey, SliderHandler>,
}

impl Registry {
    fn new() -> Self {
        Self {
            callsite_counts: HashMap::new(),
            handlers: HashMap::new(),
            sliders: HashMap::new(),
        }
    }

    fn next_key(&mut self, location: &'static Location<'static>) -> HandlerKey {
        let mut hasher = DefaultHasher::new();
        location.file().hash(&mut hasher);
        location.line().hash(&mut hasher);
        location.column().hash(&mut hasher);
        let callsite = hasher.finish();
        let entry = self.callsite_counts.entry(callsite).or_insert(0);
        let occ = *entry;
        *entry = entry.wrapping_add(1);
        (callsite, occ)
    }
}

fn format_key(prefix: &str, (callsite, occ): HandlerKey) -> String {
    format!("{prefix}{callsite:x}_{occ}")
}

fn parse_key(action_id: &str, prefix: &str) -> Option<HandlerKey> {
    let rest = action_id.strip_prefix(prefix)?;
    let (cs, occ) = rest.split_once('_')?;
    Some((u64::from_str_radix(cs, 16).ok()?, occ.parse::<u32>().ok()?))
}

thread_local! {
    static CLICK_REGISTRY: RefCell<Registry> = RefCell::new(Registry::new());
}

/// Registers a closure click handler keyed by its caller location and returns its action ID.
#[track_caller]
pub fn register_click_handler(handler: impl FnMut() + 'static) -> String {
    let loc = Location::caller();
    CLICK_REGISTRY.with(|cell| {
        let mut reg = cell.borrow_mut();
        let key = reg.next_key(loc);
        reg.handlers.insert(key, Box::new(handler));
        format_key(CB_PREFIX, key)
    })
}

/// Registers a normalized (`0.0..=1.0`) slider drag callback keyed by its caller location.
#[track_caller]
pub fn register_slider_handler(handler: impl FnMut(f32) + 'static) -> String {
    let loc = Location::caller();
    CLICK_REGISTRY.with(|cell| {
        let mut reg = cell.borrow_mut();
        let key = reg.next_key(loc);
        reg.sliders.insert(key, Box::new(handler));
        format_key(SLIDER_PREFIX, key)
    })
}

/// Invokes the slider callback associated with `action_id`, returning `true` if found.
pub fn invoke_slider_handler(action_id: &str, value: f32) -> bool {
    let Some(key) = parse_key(action_id, SLIDER_PREFIX) else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().sliders.remove(&key));
    if let Some(mut f) = handler {
        f(value.clamp(0.0, 1.0));
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().sliders.insert(key, f);
        });
        true
    } else {
        false
    }
}

/// Returns `true` when `action_id` belongs to a registered slider callback.
#[must_use]
pub fn is_slider_action(action_id: &str) -> bool {
    action_id.starts_with(SLIDER_PREFIX)
}

/// Invokes the closure handler associated with `action_id`, returning `true` if found.
pub fn invoke_click_handler(action_id: &str) -> bool {
    let Some(key) = parse_key(action_id, CB_PREFIX) else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().handlers.remove(&key));
    if let Some(mut f) = handler {
        f();
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().handlers.insert(key, f);
        });
        true
    } else {
        false
    }
}

/// Clears all registered closure click and slider handlers (call before rebuilding a view tree).
pub fn clear_click_handlers() {
    CLICK_REGISTRY.with(|cell| {
        let mut reg = cell.borrow_mut();
        reg.handlers.clear();
        reg.sliders.clear();
        reg.callsite_counts.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn register_invoke_and_clear_closure_handler() {
        clear_click_handlers();
        let count = Rc::new(Cell::new(0_i32));
        let c = Rc::clone(&count);
        let id = register_click_handler(move || c.set(c.get() + 1));
        assert!(invoke_click_handler(&id));
        assert!(invoke_click_handler(&id));
        assert_eq!(count.get(), 2);
        assert!(!invoke_click_handler("not_a_callback"));
        clear_click_handlers();
        assert!(!invoke_click_handler(&id));
    }

    #[test]
    fn slider_handler_keeps_stable_id_when_conditional_sibling_mounts() {
        fn build_tree(show_extra: bool, val: Rc<Cell<f32>>) -> String {
            clear_click_handlers();
            if show_extra {
                let _ = register_click_handler(|| {});
            }
            register_slider_handler(move |v| val.set(v))
        }

        let val = Rc::new(Cell::new(0.0_f32));
        let id_without_extra = build_tree(false, Rc::clone(&val));
        assert!(is_slider_action(&id_without_extra));
        assert!(invoke_slider_handler(&id_without_extra, 0.25));
        assert!((val.get() - 0.25).abs() < f32::EPSILON);

        // Conditional sibling mounts before the slider mid-drag: ID must stay identical!
        let id_with_extra = build_tree(true, Rc::clone(&val));
        assert_eq!(id_without_extra, id_with_extra);
        assert!(invoke_slider_handler(&id_without_extra, 0.75));
        assert!((val.get() - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn loop_callsite_assigns_distinct_occurrence_ids() {
        clear_click_handlers();
        let mut ids = Vec::new();
        for _ in 0..3 {
            ids.push(register_click_handler(|| {}));
        }
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
    }
}
