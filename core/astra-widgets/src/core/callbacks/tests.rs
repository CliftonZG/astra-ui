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
