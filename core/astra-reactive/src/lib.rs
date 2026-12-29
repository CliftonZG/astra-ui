//! Fine-grained reactive runtime for declarative UI frameworks.
//!
//! # Example
//!
//! ```rust
//! use astra_reactive::{batch, Memo, ReactiveRuntime, Signal};
//!
//! let rt = ReactiveRuntime::new();
//! let root = rt.create_scope(None);
//! let count = Signal::new(&rt, 1);
//! let doubled = Memo::new(&rt, root, {
//!     let count = count.clone();
//!     move || count.get() * 2
//! });
//!
//! assert_eq!(doubled.get(), 2);
//! batch(&rt, || {
//!     count.set(3);
//!     count.set(5);
//! });
//! assert_eq!(doubled.get(), 10);
//! ```

pub mod cx;
pub mod debounce;
pub mod mapped;
pub mod memo;
pub mod radio;
pub mod resource;
pub mod scheduler;
pub mod scope;
pub mod signal;
pub mod store;
pub use radio::{RadioListener, RadioStation};
pub use store::{FieldLens, Store as LensStore};

pub use cx::{
    batch_updates, effect, memo, on_cleanup, provide_context, signal, untrack, use_context,
    with_reactive_scope, CxMemo, CxSignal,
};
pub use mapped::{MappedMutSignal, MappedSignal};

pub use memo::{Effect, Memo};
pub use resource::Resource;
pub use scheduler::{batch, transaction, untracked, AsyncResourceState};
pub use scope::{ComputationId, ReactiveRuntime, ScopeId, SignalId};
pub use signal::{ReadSignal, Signal, State, Store};

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn fine_grained_invalidation_skips_unrelated_subscribers() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let a = Signal::new(&rt, 1);
        let b = Signal::new(&rt, 10);

        let a_runs = Rc::new(Cell::new(0));
        let b_runs = Rc::new(Cell::new(0));

        let a_clone = a.clone();
        let a_runs_c = Rc::clone(&a_runs);
        let _eff_a = Effect::new(&rt, scope, move || {
            let _ = a_clone.get();
            a_runs_c.set(a_runs_c.get() + 1);
        });

        let b_clone = b.clone();
        let b_runs_c = Rc::clone(&b_runs);
        let _eff_b = Effect::new(&rt, scope, move || {
            let _ = b_clone.get();
            b_runs_c.set(b_runs_c.get() + 1);
        });

        assert_eq!(a_runs.get(), 1);
        assert_eq!(b_runs.get(), 1);

        a.set(2);
        assert_eq!(a_runs.get(), 2);
        assert_eq!(b_runs.get(), 1);
    }

    #[test]
    fn dispose_scope_detaches_subscriptions_and_runs_cleanups() {
        let rt = ReactiveRuntime::new();
        let parent = rt.create_scope(None);
        let child = rt.create_scope(Some(parent));
        let sig = Signal::new(&rt, 0);
        let cleaned = Rc::new(Cell::new(false));
        let cleaned_c = Rc::clone(&cleaned);
        rt.on_cleanup(child, move || cleaned_c.set(true));

        let sig_c = sig.clone();
        let _eff = Effect::new(&rt, child, move || {
            let _ = sig_c.get();
        });
        assert_eq!(rt.subscriber_count(sig.id()), 1);

        rt.dispose_scope(parent);
        assert!(cleaned.get());
        assert_eq!(rt.subscriber_count(sig.id()), 0);
        assert!(!rt.is_scope_alive(child));
    }

    #[test]
    fn context_and_store_behave_predictably() {
        let rt = ReactiveRuntime::new();
        let root = rt.create_scope(None);
        let leaf = rt.create_scope(Some(root));
        rt.provide_context(root, "dark".to_string());
        assert_eq!(
            rt.use_context::<String>(leaf)
                .as_deref()
                .map(String::as_str),
            Some("dark")
        );

        let store = Store::new(&rt);
        store.set("user", "Alex".to_string());
        assert_eq!(store.get("user").as_deref(), Some("Alex"));
    }

    #[test]
    fn batch_coalesces_effect_runs() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let sig = Signal::new(&rt, 0);
        let runs = Rc::new(Cell::new(0));
        let sig_c = sig.clone();
        let runs_c = Rc::clone(&runs);
        let _eff = Effect::new(&rt, scope, move || {
            let _ = sig_c.get();
            runs_c.set(runs_c.get() + 1);
        });
        assert_eq!(runs.get(), 1);
        batch(&rt, || {
            sig.set(1);
            sig.set(2);
            sig.set(3);
        });
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn memo_eq_cutoff_stops_downstream_propagation_when_output_unchanged() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let scroll_y = Signal::new(&rt, 100.0_f32);
        let first_row = Memo::new_eq(&rt, scope, {
            let scroll_y = scroll_y.clone();
            move || (scroll_y.get() / 28.0) as usize
        });
        assert_eq!(first_row.get(), 3);

        let effect_runs = Rc::new(Cell::new(0));
        let row_c = first_row.clone();
        let runs_c = Rc::clone(&effect_runs);
        let _eff = Effect::new(&rt, scope, move || {
            let _ = row_c.get();
            runs_c.set(runs_c.get() + 1);
        });
        assert_eq!(effect_runs.get(), 1);

        // Still row 3 -> downstream effect must NOT re-run.
        scroll_y.set(104.0);
        assert_eq!(first_row.get(), 3);
        assert_eq!(effect_runs.get(), 1);

        // Crosses into row 4 -> downstream effect runs once.
        scroll_y.set(120.0);
        assert_eq!(first_row.get(), 4);
        assert_eq!(effect_runs.get(), 2);
    }

    #[test]
    fn untracked_reads_do_not_subscribe_active_effect() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let a = Signal::new(&rt, 1);
        let b = Signal::new(&rt, 10);
        let runs = Rc::new(Cell::new(0));

        let rt_c = rt.clone();
        let a_c = a.clone();
        let b_c = b.clone();
        let runs_c = Rc::clone(&runs);
        let _eff = Effect::new(&rt, scope, move || {
            let _ = a_c.get();
            let _ = untracked(&rt_c, || b_c.get());
            runs_c.set(runs_c.get() + 1);
        });
        assert_eq!(runs.get(), 1);

        b.set(20);
        assert_eq!(runs.get(), 1);

        a.set(2);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn copy_signals_work_across_multiple_closures_without_clone() {
        with_reactive_scope(|| {
            let count = signal(0);
            let hits = Rc::new(Cell::new(0));
            let hits_c = Rc::clone(&hits);
            effect(move || {
                // `count` is Copy — zero `.clone()` boilerplate!
                let _ = count.get();
                hits_c.set(hits_c.get() + 1);
            });
            assert_eq!(hits.get(), 1);
            count.update(|n| *n += 1);
            count.set(5);
            assert_eq!(count.get(), 5);
            assert_eq!(hits.get(), 3);
        });
    }

    #[test]
    fn memo_free_fn_stops_downstream_effects_on_equal_output() {
        with_reactive_scope(|| {
            let raw = signal(10);
            let clamped = memo(move || raw.get().clamp(0, 100));
            let runs = Rc::new(Cell::new(0));
            let runs_c = Rc::clone(&runs);
            effect(move || {
                let _ = clamped.get();
                runs_c.set(runs_c.get() + 1);
            });
            assert_eq!(runs.get(), 1);
            raw.set(120);
            assert_eq!(clamped.get(), 100);
            assert_eq!(runs.get(), 2);
            raw.set(250);
            assert_eq!(clamped.get(), 100);
            assert_eq!(runs.get(), 2);
        });
    }

    #[test]
    fn with_reactive_scope_disposes_effects_on_exit() {
        let count = signal(0);
        let hits = Rc::new(Cell::new(0));
        with_reactive_scope(|| {
            let hits_c = Rc::clone(&hits);
            effect(move || {
                let _ = count.get();
                hits_c.set(hits_c.get() + 1);
            });
            count.set(1);
            assert_eq!(hits.get(), 2);
        });
        count.set(2);
        assert_eq!(hits.get(), 2);
    }
}
