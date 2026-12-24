//! Thread-local registry for typed `on_click(|| ...)` closure callbacks.
//!
//! Keeps [`crate::ViewModifier`] `Clone + PartialEq + Serialize + Deserialize` while letting
//! human and AI callers write direct closure handlers without magic action-ID strings.

use std::cell::RefCell;
use std::collections::HashMap;

const CB_PREFIX: &str = "__astra_cb_";

type ClickHandler = Box<dyn FnMut() + 'static>;

struct Registry {
    next_id: u64,
    handlers: HashMap<u64, ClickHandler>,
}

impl Registry {
    fn new() -> Self {
        Self {
            next_id: 1,
            handlers: HashMap::new(),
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

/// Clears all registered closure click handlers (call before rebuilding a view tree).
pub fn clear_click_handlers() {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut().handlers.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn register_invoke_and_clear_closure_handler() {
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
}
