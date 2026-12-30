use astra_reactive::{batch_updates, effect, memo, on_cleanup, signal, untrack, with_reactive_scope};
use std::cell::{Cell, RefCell};
use std::panic::catch_unwind;
use std::rc::Rc;

#[test]
fn scopes_release_signals_and_memos_after_cleanup() {
    let (source, derived) = with_reactive_scope(|| {
        let payload = Rc::new(1);
        let capture = Rc::new(2);
        let refs = (Rc::downgrade(&payload), Rc::downgrade(&capture));
        let value = signal(payload);
        let doubled = memo(move || value.get().as_ref() * *capture);
        on_cleanup(move || assert_eq!(doubled.get(), 2));
        refs
    });
    assert!(source.upgrade().is_none());
    assert!(derived.upgrade().is_none());
}

#[test]
fn effects_only_observe_settled_memos() {
    with_reactive_scope(|| {
        let n = signal(1);
        let double = memo(move || n.get() * 2);
        let triple = memo(move || n.get() + double.get());
        let log = Rc::new(RefCell::new(Vec::new()));
        let record = log.clone();
        effect(move || {
            record
                .borrow_mut()
                .push((n.get(), double.get(), triple.get()))
        });
        n.set(2);
        batch_updates(|| {
            n.set(3);
            n.set(4);
        });
        assert_eq!(*log.borrow(), [(1, 2, 3), (2, 4, 6), (4, 8, 12)]);
    });
}

#[test]
fn recovered_panics_restore_batch_and_observer_state() {
    with_reactive_scope(|| {
        let count = signal(0);
        let last = Rc::new(Cell::new(0));
        let seen = last.clone();
        effect(move || {
            let n = count.get();
            if n == 1 {
                untrack(|| panic!("cancel this update"));
            }
            seen.set(n);
        });
        assert!(catch_unwind(|| count.set(1)).is_err());
        count.set(2);
        assert_eq!(last.get(), 2);
        assert!(catch_unwind(|| batch_updates(|| panic!("cancel batch"))).is_err());
        count.set(3);
        assert_eq!(last.get(), 3);
    });
}

#[test]
fn unwinding_disposes_the_child_but_keeps_its_parent() {
    with_reactive_scope(|| {
        let cleanups = signal(0);
        let result = catch_unwind(|| {
            with_reactive_scope(|| {
                on_cleanup(move || cleanups.update(|n| *n += 1));
                panic!("cancel child");
            })
        });
        assert!(result.is_err());
        assert_eq!(cleanups.get(), 1);
    });
}
