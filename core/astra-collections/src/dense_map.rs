//! Zero-dependency, 100%-safe O(1) array-backed map for sequential `u64` node IDs.
//!
//! Dense IDs (`id < MAX_DENSE_ID`) index directly into a contiguous `Vec<Option<V>>` with zero
//! hashing, zero SipHash, and zero red-black-tree pointer chasing. Sparse/large IDs fall back
//! cleanly to a `BTreeMap<u64, V>` so arbitrary caller IDs never waste memory.

use std::collections::BTreeMap;

/// Upper bound for direct array indexing (`262_144` slots).
pub const MAX_DENSE_ID: usize = 1 << 18;

/// Array-backed map for dense `u64` IDs with transparent `BTreeMap` overflow for sparse IDs.
#[derive(Debug, Clone)]
pub struct DenseIdMap<V> {
    dense: Vec<Option<V>>,
    overflow: BTreeMap<u64, V>,
    len: usize,
}

impl<V> Default for DenseIdMap<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> DenseIdMap<V> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            dense: Vec::new(),
            overflow: BTreeMap::new(),
            len: 0,
        }
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    #[must_use]
    pub fn dense_len(&self) -> usize {
        self.dense.len()
    }

    #[inline]
    #[must_use]
    pub fn overflow_is_empty(&self) -> bool {
        self.overflow.is_empty()
    }

    #[inline]
    pub fn insert(&mut self, id: u64, value: V) -> Option<V> {
        if let Ok(idx) = usize::try_from(id) {
            if idx < MAX_DENSE_ID {
                if idx >= self.dense.len() {
                    self.dense.resize_with(idx + 1, || None);
                }
                let prev = self.dense[idx].replace(value);
                if prev.is_none() {
                    self.len += 1;
                }
                return prev;
            }
        }
        let prev = self.overflow.insert(id, value);
        if prev.is_none() {
            self.len += 1;
        }
        prev
    }

    #[inline]
    #[must_use]
    pub fn get(&self, id: &u64) -> Option<&V> {
        if (*id) < (MAX_DENSE_ID as u64) {
            return self.dense.get(*id as usize).and_then(Option::as_ref);
        }
        self.overflow.get(id)
    }

    #[inline]
    #[must_use]
    pub fn get_mut(&mut self, id: &u64) -> Option<&mut V> {
        if (*id) < (MAX_DENSE_ID as u64) {
            return self.dense.get_mut(*id as usize).and_then(Option::as_mut);
        }
        self.overflow.get_mut(id)
    }

    #[inline]
    #[must_use]
    pub fn contains_key(&self, id: &u64) -> bool {
        self.get(id).is_some()
    }

    #[inline]
    pub fn remove(&mut self, id: &u64) -> Option<V> {
        let prev = if (*id) < (MAX_DENSE_ID as u64) {
            self.dense.get_mut(*id as usize).and_then(Option::take)
        } else {
            self.overflow.remove(id)
        };
        if prev.is_some() {
            self.len -= 1;
        }
        prev
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.dense
            .iter_mut()
            .filter_map(Option::as_mut)
            .chain(self.overflow.values_mut())
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (u64, &mut V)> {
        let dense = self
            .dense
            .iter_mut()
            .enumerate()
            .filter_map(|(idx, slot)| slot.as_mut().map(|v| (idx as u64, v)));
        let overflow = self.overflow.iter_mut().map(|(&id, v)| (id, v));
        dense.chain(overflow)
    }

    pub fn clear(&mut self) {
        self.dense.clear();
        self.overflow.clear();
        self.len = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_and_sparse_ids_roundtrip_and_track_len() {
        let mut map = DenseIdMap::new();
        assert!(map.is_empty());
        assert!(map.overflow_is_empty());
        assert_eq!(map.insert(1, "a"), None);
        assert_eq!(map.insert(10, "b"), None);
        assert_eq!(map.insert(u64::MAX, "far"), None);
        assert!(!map.overflow_is_empty());
        assert_eq!(map.dense_len(), 11);
        assert_eq!(map.len(), 3);
        assert_eq!(map.get(&1), Some(&"a"));
        assert_eq!(map.get(&10), Some(&"b"));
        assert_eq!(map.get(&u64::MAX), Some(&"far"));
        assert_eq!(map.get(&2), None);
        assert_eq!(map.insert(1, "a2"), Some("a"));
        assert_eq!(map.len(), 3);
        assert_eq!(map.remove(&10), Some("b"));
        assert_eq!(map.remove(&10), None);
        assert_eq!(map.len(), 2);
        map.clear();
        assert!(map.is_empty());
        assert!(map.overflow_is_empty());
        assert_eq!(map.dense_len(), 0);
    }
}
