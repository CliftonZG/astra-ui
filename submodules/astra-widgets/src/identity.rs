//! Parent-local key matching. Unkeyed children retain positional identity.
use crate::{ViewId, ViewNode};
use std::collections::{BTreeMap, BTreeSet};

impl ViewNode {
    #[must_use]
    pub fn has_keys(&self) -> bool {
        self.modifiers.key.is_some() || self.children.iter().any(Self::has_keys)
    }

    /// Reject ambiguous identity before changing any retained state.
    ///
    /// # Panics
    /// Panics if siblings share a key. Equal keys under different parents are valid.
    pub fn validate_keys(&self) {
        let mut keys = BTreeSet::new();
        for child in &self.children {
            if let Some(key) = &child.modifiers.key {
                assert!(
                    keys.insert(key),
                    "duplicate sibling key `{key}` under {} (node {})",
                    self.kind,
                    self.id.0
                );
            }
            child.validate_keys();
        }
    }
}

fn compatible(next: &ViewNode, old: &ViewNode) -> bool {
    next.kind == old.kind
        && next.modifiers.key == old.modifiers.key
        && next.modifiers.content_type == old.modifiers.content_type
        && next.modifiers.extent_cache == old.modifiers.extent_cache
        && next.modifiers.field_id == old.modifiers.field_id
        && next.modifiers.scroll_id == old.modifiers.scroll_id
}

pub(super) fn assign(next: &mut ViewNode, old: Option<&ViewNode>, next_id: &mut u64) {
    let old = old.filter(|old| compatible(next, old));
    next.id = if let Some(old) = old {
        old.id
    } else {
        let id = ViewId(*next_id);
        *next_id = next_id.checked_add(1).expect("exhausted view IDs");
        id
    };
    let keyed: BTreeMap<_, _> = old
        .into_iter()
        .flat_map(|old| &old.children)
        .filter_map(|node| Some((node.modifiers.key.as_deref()?, node)))
        .collect();
    for (index, child) in next.children.iter_mut().enumerate() {
        let previous = if let Some(key) = &child.modifiers.key {
            keyed.get(key.as_str()).copied()
        } else {
            old.and_then(|parent| parent.children.get(index))
                .filter(|node| node.modifiers.key.is_none())
        };
        assign(child, previous, next_id);
    }
}
