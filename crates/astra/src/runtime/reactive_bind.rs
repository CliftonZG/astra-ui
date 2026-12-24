//! Fine-grained reactive bindings connecting `astra_reactive::Signal` values
//! directly to leaf `ViewNode` labels without rebuilding the full view tree.

use std::fmt;

/// A single reactive label binding targeting a specific leaf node by ID.
pub struct LabelBinding {
    pub node_id: u64,
    compute: Box<dyn Fn() -> String>,
    last_value: Option<String>,
}

impl fmt::Debug for LabelBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LabelBinding")
            .field("node_id", &self.node_id)
            .field("last_value", &self.last_value)
            .finish_non_exhaustive()
    }
}

/// Registry of fine-grained reactive label bindings for leaf view nodes.
///
/// Each bound node computes its current label on demand during [`Self::poll_changed`]
/// and only emits a patch when the resulting string differs from its last observed value.
#[derive(Debug, Default)]
pub struct ReactiveBindings {
    bindings: Vec<LabelBinding>,
}

impl ReactiveBindings {
    /// Creates an empty reactive binding registry.
    pub fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    /// Binds a leaf node ID to a reactive label computation.
    ///
    /// Replaces any existing binding registered for `node_id` and resets its
    /// cached value so the next [`Self::poll_changed`] emits the new label.
    pub fn bind_label<F: Fn() -> String + 'static>(&mut self, node_id: u64, compute: F) {
        let binding = LabelBinding {
            node_id,
            compute: Box::new(compute),
            last_value: None,
        };
        if let Some(existing) = self.bindings.iter_mut().find(|b| b.node_id == node_id) {
            *existing = binding;
        } else {
            self.bindings.push(binding);
        }
    }

    /// Removes the binding for `node_id`, if present.
    pub fn unbind(&mut self, node_id: u64) {
        self.bindings.retain(|b| b.node_id != node_id);
    }

    /// Removes all registered bindings.
    pub fn clear(&mut self) {
        self.bindings.clear();
    }

    /// Returns the number of registered bindings.
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Returns `true` if no bindings are registered.
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Evaluates every registered binding and returns only the `(node_id, new_label)`
    /// pairs whose computed string changed since the last poll.
    pub fn poll_changed(&mut self) -> Vec<(u64, String)> {
        let mut changed = Vec::new();
        for binding in &mut self.bindings {
            let next = (binding.compute)();
            if binding.last_value.as_deref() != Some(next.as_str()) {
                binding.last_value = Some(next.clone());
                changed.push((binding.node_id, next));
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_reactive::{ReactiveRuntime, Signal};

    #[test]
    fn poll_changed_emits_initial_and_only_dirty_signals() {
        let rt = ReactiveRuntime::new();
        let count = Signal::new(&rt, 1_i32);
        let title = Signal::new(&rt, "Idle".to_string());

        let mut bindings = ReactiveBindings::new();
        let count_r = count.clone();
        bindings.bind_label(10, move || format!("Count: {}", count_r.get()));
        let title_r = title.clone();
        bindings.bind_label(20, move || title_r.get());

        assert_eq!(bindings.len(), 2);
        assert!(!bindings.is_empty());

        assert_eq!(
            bindings.poll_changed(),
            vec![(10, "Count: 1".to_string()), (20, "Idle".to_string())]
        );
        assert!(bindings.poll_changed().is_empty());

        count.set(2);
        assert_eq!(bindings.poll_changed(), vec![(10, "Count: 2".to_string())]);

        // Writing the same value produces no diff.
        count.set(2);
        assert!(bindings.poll_changed().is_empty());

        title.set("Running".to_string());
        assert_eq!(bindings.poll_changed(), vec![(20, "Running".to_string())]);
    }

    #[test]
    fn bind_label_replaces_existing_binding_for_same_node() {
        let rt = ReactiveRuntime::new();
        let first = Signal::new(&rt, "A".to_string());
        let second = Signal::new(&rt, "B".to_string());

        let mut bindings = ReactiveBindings::new();
        let first_r = first.clone();
        bindings.bind_label(7, move || first_r.get());
        assert_eq!(bindings.poll_changed(), vec![(7, "A".to_string())]);

        let second_r = second.clone();
        bindings.bind_label(7, move || second_r.get());
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings.poll_changed(), vec![(7, "B".to_string())]);
    }

    #[test]
    fn unbind_and_clear_remove_bindings() {
        let mut bindings = ReactiveBindings::new();
        bindings.bind_label(1, || "one".to_string());
        bindings.bind_label(2, || "two".to_string());
        assert_eq!(bindings.len(), 2);

        bindings.unbind(1);
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings.poll_changed(), vec![(2, "two".to_string())]);

        // Unbinding an absent node is a no-op.
        bindings.unbind(999);
        assert_eq!(bindings.len(), 1);

        bindings.clear();
        assert!(bindings.is_empty());
        assert_eq!(bindings.len(), 0);
        assert!(bindings.poll_changed().is_empty());
    }
}
