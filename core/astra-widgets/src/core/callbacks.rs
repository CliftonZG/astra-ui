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
const TEXT_PREFIX: &str = "__astra_text_";

type ClickHandler = Box<dyn FnMut() + 'static>;
type SliderHandler = Box<dyn FnMut(f32) + 'static>;
type TextHandler = Box<dyn FnMut(String) + 'static>;
type HandlerKey = (u64, u32);

struct WindowCallbacks {
    callsite_counts: HashMap<u64, u32>,
    handlers: HashMap<HandlerKey, ClickHandler>,
    sliders: HashMap<HandlerKey, SliderHandler>,
    texts: HashMap<HandlerKey, TextHandler>,
    /// A snapshot of named text-field values the host publishes each frame, so a click handler
    /// (which has no reference to the host) can read "the current composer text". Keyed by
    /// `field_id`. See [`publish_field_values`] / [`current_field_value`].
    field_values: HashMap<String, String>,
    /// Field writes requested by handlers, applied by the host next frame (the symmetric write
    /// path). See [`request_set_field_value`] / [`take_pending_field_writes`].
    pending_writes: Vec<(String, String)>,
    /// Scroll positions requested by app code, applied by the host next frame.
    pending_scrolls: Vec<(String, f32, f32)>,
}

/// Per-app owned callback bus wrapping [`WindowCallbacks`] so hosts and parallel tests can
/// register and invoke closures directly on an `AstraApp` without `thread_local!` coupling.
#[derive(Default)]
pub struct CallbackBus {
    inner: WindowCallbacks,
}

impl CallbackBus {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: WindowCallbacks::new(),
        }
    }

    #[track_caller]
    pub fn register_click(&mut self, handler: impl FnMut() + 'static) -> String {
        self.register_click_at(Location::caller(), handler)
    }

    pub(crate) fn register_click_at(
        &mut self,
        loc: &'static Location<'static>,
        handler: impl FnMut() + 'static,
    ) -> String {
        let key = self.inner.next_key(loc);
        self.inner.handlers.insert(key, Box::new(handler));
        format_key(CB_PREFIX, key)
    }

    pub fn invoke_click(&mut self, action_id: &str) -> bool {
        let Some(key) = parse_key(action_id, CB_PREFIX) else {
            return false;
        };
        let Some(mut handler) = self.inner.handlers.remove(&key) else {
            return false;
        };
        handler();
        self.inner.handlers.entry(key).or_insert(handler);
        true
    }

    #[track_caller]
    pub fn register_slider(&mut self, handler: impl FnMut(f32) + 'static) -> String {
        self.register_slider_at(Location::caller(), handler)
    }

    pub(crate) fn register_slider_at(
        &mut self,
        loc: &'static Location<'static>,
        handler: impl FnMut(f32) + 'static,
    ) -> String {
        let key = self.inner.next_key(loc);
        self.inner.sliders.insert(key, Box::new(handler));
        format_key(SLIDER_PREFIX, key)
    }

    pub fn invoke_slider(&mut self, action_id: &str, value: f32) -> bool {
        let Some(key) = parse_key(action_id, SLIDER_PREFIX) else {
            return false;
        };
        let Some(mut handler) = self.inner.sliders.remove(&key) else {
            return false;
        };
        handler(value.clamp(0.0, 1.0));
        self.inner.sliders.entry(key).or_insert(handler);
        true
    }

    #[track_caller]
    pub fn register_text(&mut self, handler: impl FnMut(String) + 'static) -> String {
        self.register_text_at(Location::caller(), handler)
    }

    pub(crate) fn register_text_at(
        &mut self,
        loc: &'static Location<'static>,
        handler: impl FnMut(String) + 'static,
    ) -> String {
        let key = self.inner.next_key(loc);
        self.inner.texts.insert(key, Box::new(handler));
        format_key(TEXT_PREFIX, key)
    }

    pub fn invoke_text(&mut self, action_id: &str, value: &str) -> bool {
        let Some(key) = parse_key(action_id, TEXT_PREFIX) else {
            return false;
        };
        let Some(mut handler) = self.inner.texts.remove(&key) else {
            return false;
        };
        handler(value.to_owned());
        self.inner.texts.entry(key).or_insert(handler);
        true
    }

    pub fn clear(&mut self) {
        self.inner.callsite_counts.clear();
        self.inner.handlers.clear();
        self.inner.sliders.clear();
        self.inner.texts.clear();
        self.inner.field_values.clear();
        self.inner.pending_writes.clear();
        self.inner.pending_scrolls.clear();
    }
}

impl Default for WindowCallbacks {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowCallbacks {
    fn new() -> Self {
        Self {
            callsite_counts: HashMap::new(),
            handlers: HashMap::new(),
            sliders: HashMap::new(),
            texts: HashMap::new(),
            field_values: HashMap::new(),
            pending_writes: Vec::new(),
            pending_scrolls: Vec::new(),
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

    fn clear(&mut self) {
        self.handlers.clear();
        self.sliders.clear();
        self.texts.clear();
        self.callsite_counts.clear();
    }
}

struct Registry {
    active_window: String,
    windows: HashMap<String, CallbackBus>,
}

impl Registry {
    fn new() -> Self {
        Self {
            active_window: "default".to_string(),
            windows: HashMap::new(),
        }
    }

    fn current_mut(&mut self) -> &mut WindowCallbacks {
        &mut self
            .windows
            .entry(self.active_window.clone())
            .or_default()
            .inner
    }

    fn current_bus_mut(&mut self) -> &mut CallbackBus {
        self.windows
            .entry(self.active_window.clone())
            .or_default()
    }
}

/// Switches the active window scope for subsequent callback registration, invocation, and clears.
pub fn set_active_callback_window(label: &str) {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut().active_window = label.to_string();
    });
}

/// Clears callbacks registered only for `label`, leaving other open windows untouched.
pub fn clear_window_click_handlers(label: &str) {
    CLICK_REGISTRY.with(|cell| {
        if let Some(win) = cell.borrow_mut().windows.get_mut(label) {
            win.inner.clear();
        }
    });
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
    CLICK_REGISTRY.with(|cell| cell.borrow_mut().current_bus_mut().register_click_at(loc, handler))
}

/// Registers a normalized (`0.0..=1.0`) slider drag callback keyed by its caller location.
#[track_caller]
pub fn register_slider_handler(handler: impl FnMut(f32) + 'static) -> String {
    let loc = Location::caller();
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut()
            .current_bus_mut()
            .register_slider_at(loc, handler)
    })
}

/// Invokes the slider callback associated with `action_id`, returning `true` if found.
pub fn invoke_slider_handler(action_id: &str, value: f32) -> bool {
    let Some(key) = parse_key(action_id, SLIDER_PREFIX) else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().current_mut().sliders.remove(&key));
    if let Some(mut f) = handler {
        f(value.clamp(0.0, 1.0));
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().current_mut().sliders.insert(key, f);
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

/// Registers a text-submit callback keyed by its caller location and returns its action ID. The
/// handler receives the field's current text when the field is submitted (Enter on a single-line
/// field). Mirrors [`register_slider_handler`] for the text-input pipeline.
#[track_caller]
pub fn register_text_handler(handler: impl FnMut(String) + 'static) -> String {
    let loc = Location::caller();
    CLICK_REGISTRY.with(|cell| cell.borrow_mut().current_bus_mut().register_text_at(loc, handler))
}

/// Invokes the text-submit callback associated with `action_id` with `value`, returning `true` if
/// one was found. Re-inserts the handler so repeated submits keep working.
pub fn invoke_text_handler(action_id: &str, value: &str) -> bool {
    let Some(key) = parse_key(action_id, TEXT_PREFIX) else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().current_mut().texts.remove(&key));
    if let Some(mut f) = handler {
        f(value.to_owned());
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().current_mut().texts.insert(key, f);
        });
        true
    } else {
        false
    }
}

/// Returns `true` when `action_id` belongs to a registered text-submit callback.
#[must_use]
pub fn is_text_action(action_id: &str) -> bool {
    action_id.starts_with(TEXT_PREFIX)
}

/// Publishes the current named text-field values for the active window scope. The host calls this
/// after each frame so a click handler can read a field it does not own (e.g. a Send button
/// reading the composer). Replaces the previous snapshot wholesale.
pub fn publish_field_values(values: HashMap<String, String>) {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut().current_mut().field_values = values;
    });
}

/// Reads a published field value by `field_id` from the active window scope, or `None` when no
/// field with that id was present in the last published snapshot. Lets a click (or any) handler
/// read live input text through the `run_app` model. Returns an owned `String` because the handler
/// runs outside the host borrow.
#[must_use]
pub fn current_field_value(field_id: &str) -> Option<String> {
    CLICK_REGISTRY.with(|cell| {
        let reg = cell.borrow();
        reg.windows
            .get(&reg.active_window)
            .and_then(|w| w.inner.field_values.get(field_id).cloned())
    })
}

/// Requests that the host set `field_id`'s text to `value` on its next frame. Lets a handler write
/// a field it does not own — the symmetric write path to [`current_field_value`] (e.g. clearing
/// the composer after Send). The host drains these via [`take_pending_field_writes`].
pub fn request_set_field_value(field_id: impl Into<String>, value: impl Into<String>) {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut()
            .current_mut()
            .pending_writes
            .push((field_id.into(), value.into()));
    });
}

/// Drains the queued field writes for the active window (host-only; applied each frame).
#[must_use]
pub fn take_pending_field_writes() -> Vec<(String, String)> {
    CLICK_REGISTRY.with(|cell| std::mem::take(&mut cell.borrow_mut().current_mut().pending_writes))
}

/// Invokes the closure handler associated with `action_id`, returning `true` if found.
pub fn invoke_click_handler(action_id: &str) -> bool {
    let Some(key) = parse_key(action_id, CB_PREFIX) else {
        return false;
    };
    let handler = CLICK_REGISTRY.with(|cell| cell.borrow_mut().current_mut().handlers.remove(&key));
    if let Some(mut f) = handler {
        f();
        CLICK_REGISTRY.with(|cell| {
            cell.borrow_mut().current_mut().handlers.insert(key, f);
        });
        true
    } else {
        false
    }
}

/// Clears all registered closure click and slider handlers for the active window scope.
pub fn clear_click_handlers() {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut().current_mut().clear();
    });
}

/// Requests that the host scroll the container named `scroll_id` to `(x, y)` on its next frame.
/// Offsets are clamped to the content, so `f32::MAX` means "the end" (follow new chat output).
pub fn request_scroll_offset(scroll_id: impl Into<String>, x: f32, y: f32) {
    CLICK_REGISTRY.with(|cell| {
        cell.borrow_mut()
            .current_mut()
            .pending_scrolls
            .push((scroll_id.into(), x, y));
    });
}

/// Drains the queued scroll requests for the active window (host-only).
#[must_use]
pub fn take_pending_scrolls() -> Vec<(String, f32, f32)> {
    CLICK_REGISTRY.with(|cell| std::mem::take(&mut cell.borrow_mut().current_mut().pending_scrolls))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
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
    fn text_handler_registers_invokes_with_value_and_clears() {
        clear_click_handlers();
        let last = Rc::new(RefCell::new(String::new()));
        let sink = Rc::clone(&last);
        let id = register_text_handler(move |v| *sink.borrow_mut() = v);
        assert!(is_text_action(&id));
        assert!(invoke_text_handler(&id, "hello"));
        assert_eq!(&*last.borrow(), "hello");
        // Repeated submit works (handler re-inserted).
        assert!(invoke_text_handler(&id, "again"));
        assert_eq!(&*last.borrow(), "again");
        assert!(!invoke_text_handler("not_a_text_action", "x"));
        clear_click_handlers();
        assert!(!invoke_text_handler(&id, "after clear"));
    }

    #[test]
    fn field_value_bus_publishes_reads_and_queues_writes() {
        set_active_callback_window("fields_test");
        clear_click_handlers();
        let mut snapshot = HashMap::new();
        snapshot.insert("composer".to_string(), "hello".to_string());
        publish_field_values(snapshot);
        assert_eq!(current_field_value("composer").as_deref(), Some("hello"));
        assert_eq!(current_field_value("missing"), None);

        request_set_field_value("composer", "");
        request_set_field_value("title", "Draft");
        let writes = take_pending_field_writes();
        assert_eq!(
            writes,
            vec![
                ("composer".to_string(), String::new()),
                ("title".to_string(), "Draft".to_string()),
            ]
        );
        // Drained: a second take yields nothing.
        assert!(take_pending_field_writes().is_empty());
        set_active_callback_window("default");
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

    #[test]
    fn per_window_scope_isolates_clear_and_invoke() {
        set_active_callback_window("win_a");
        clear_click_handlers();
        let a_hits = Rc::new(Cell::new(0));
        let a_c = Rc::clone(&a_hits);
        let id_a = register_click_handler(move || a_c.set(a_c.get() + 1));

        set_active_callback_window("win_b");
        clear_click_handlers();
        let b_hits = Rc::new(Cell::new(0));
        let b_c = Rc::clone(&b_hits);
        let id_b = register_click_handler(move || b_c.set(b_c.get() + 1));

        // Clearing window B must NOT clear window A's handler.
        clear_window_click_handlers("win_b");
        set_active_callback_window("win_b");
        assert!(!invoke_click_handler(&id_b));

        set_active_callback_window("win_a");
        assert!(invoke_click_handler(&id_a));
        assert_eq!(a_hits.get(), 1);
        assert_eq!(b_hits.get(), 0);
        set_active_callback_window("default");
    }

    #[test]
    fn callback_bus_roundtrips_click_slider_text_and_clear() {
        let mut bus = CallbackBus::new();
        let clicks = Rc::new(Cell::new(0));
        let c = Rc::clone(&clicks);
        let click_id = bus.register_click(move || c.set(c.get() + 1));

        let last_slider = Rc::new(Cell::new(-1.0_f32));
        let s = Rc::clone(&last_slider);
        let slider_id = bus.register_slider(move |v| s.set(v));

        let last_text = Rc::new(RefCell::new(String::new()));
        let t = Rc::clone(&last_text);
        let text_id = bus.register_text(move |v| *t.borrow_mut() = v);

        assert!(bus.invoke_click(&click_id));
        assert!(bus.invoke_click(&click_id));
        assert_eq!(clicks.get(), 2);
        assert!(!bus.invoke_click("not_a_callback"));

        assert!(bus.invoke_slider(&slider_id, 1.5));
        assert_eq!(last_slider.get(), 1.0);
        assert!(bus.invoke_slider(&slider_id, 0.4));
        assert!((last_slider.get() - 0.4).abs() < 1e-6);

        assert!(bus.invoke_text(&text_id, "swee"));
        assert_eq!(last_text.borrow().as_str(), "swee");

        bus.clear();
        assert!(!bus.invoke_click(&click_id));
        assert!(!bus.invoke_slider(&slider_id, 0.5));
        assert!(!bus.invoke_text(&text_id, "after"));
    }
}
