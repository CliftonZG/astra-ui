//! The [`ModifiedView`] wrapper that applies a modifier closure onto a lowered node.

use crate::view::{View, ViewModifier, ViewNode};

/// Wrapper applying a modifier closure onto any [`View`]'s lowered [`ViewNode`].
pub struct ModifiedView<V> {
    pub(super) inner: V,
    pub(super) apply: Box<dyn FnOnce(&mut ViewModifier)>,
}

impl<V> ModifiedView<V> {
    /// Apply a custom modifier when the owning view is lowered into a host.
    pub fn new(inner: V, apply: impl FnOnce(&mut ViewModifier) + 'static) -> Self {
        Self {
            inner,
            apply: Box::new(apply),
        }
    }
}

impl<V: View> View for ModifiedView<V> {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let mut node = self.inner.into_node(next_id);
        (self.apply)(&mut node.modifiers);
        node
    }
}
