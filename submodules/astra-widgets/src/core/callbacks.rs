//! Thread-local registry for typed `on_click(|| ...)` closure callbacks.
//!
//! Keeps [`crate::ViewModifier`] `Clone + PartialEq + Serialize + Deserialize` while letting
//! human and AI callers write direct closure handlers without magic action-ID strings.

use std::cell::RefCell;
use std::collections::HashMap;

const CB_PREFIX: &str = "__astra_cb_";
const SLIDER_PREFIX: &str = "__astra_slider_";

type ClickHandler = Box<dyn FnMut() + 'static>;
type SliderHandler = Box<dyn FnMut(f32) + 'static>;

struct Registry {
    next_id: u64,
    handlers: HashMap<u64, ClickHandler>,
    sliders: HashMap<u64, SliderHandler>,
}

impl Registry {
    fn new() -> Self {
        Self {
            next_id: 1,
            handlers: HashMap::new(),
            sliders: HashMap::new(),
        }
    }
}

thread_local! {
    static CLICK_REGISTRY: RefCell<Registry> = RefCell::new(Registry::new());
}

/// Registers a closure click handler and returns its generated action ID.
pub fn register_click_handler(handler: impl FnMut() + 'static) -> String {
    CLICK_REGISTRY.with(|cell| {
        let mut reg = cell.borrow_mut();
        let id = reg.next_id;
        reg.next_id = reg.next_id.wrapping_add(1).max(1);
        reg.handlers.insert(id, Box::new(handler));
        format!("{CB_PREFIX}{id}")
    })
}

/// Registers a normalized (`0.0..=1.0`) slider drag callback and returns its generated action ID.
pub fn register_slider_handler(handler: impl FnMut(f32) + 'static) -> String {
    CLICK_REGISTRY.with(|cell| {
        let mut reg = cell.borrow_mut();
        let id = reg.next_id;
        reg.next_id = reg.next_id.wrapping_add(1).max(1);
        reg.sliders.insert(id, Box::new(handler));
        format!("{SLIDER_PREFIX}{id}")
    })
}

/// Invokes the slider callback associated with `action_id`, returning `true` if found.
pub fn invoke_slider_handler(action_id: &str, value: f32) -> bool {
    let Some(id_str) = action_id.strip_prefix(SLIDER_PREFIX) else {
        return false;
    };
    let Ok(id) = id_str.parse::<u64>() else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().sliders.remove(&id));
    if let Some(mut f) = handler {
        f(value.clamp(0.0, 1.0));
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().sliders.insert(id, f);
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
    let Some(id_str) = action_id.strip_prefix(CB_PREFIX) else {
        return false;
    };
    let Ok(id) = id_str.parse::<u64>() else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().handlers.remove(&id));
    if let Some(mut f) = handler {
        f();
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().handlers.insert(id, f);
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
        reg.next_id = 1;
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
    fn slider_handler_keeps_stable_id_across_rebuild() {
        clear_click_handlers();
        let val = Rc::new(Cell::new(0.0_f32));
        let v1 = Rc::clone(&val);
        let id_before = register_slider_handler(move |v| v1.set(v));
        assert!(is_slider_action(&id_before));
        assert!(invoke_slider_handler(&id_before, 0.25));
        assert!((val.get() - 0.25).abs() < f32::EPSILON);

        // Simulate rebuilding the same view tree mid-drag.
        clear_click_handlers();
        let v2 = Rc::clone(&val);
        let id_after = register_slider_handler(move |v| v2.set(v));
        assert_eq!(id_before, id_after);
        assert!(invoke_slider_handler(&id_before, 0.75));
        assert!((val.get() - 0.75).abs() < f32::EPSILON);
    }
}
