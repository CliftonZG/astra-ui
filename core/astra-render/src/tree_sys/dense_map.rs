//! Zero-dependency, 100%-safe O(1) array-backed map for sequential `u64` node IDs.
//!
//! Dense IDs (`id < MAX_DENSE`) index directly into a contiguous `Vec<Option<V>>` with zero
//! hashing, zero SipHash, and zero red-black-tree pointer chasing. Sparse/large IDs fall back
//! cleanly to a `BTreeMap<u64, V>` so arbitrary caller IDs never waste memory.

use std::collections::BTreeMap;

/// Upper bound for direct array indexing (`262_144` slots).
pub(crate) const MAX_DENSE: usize = 1 << 18;

#[derive(Debug)]
pub(crate) struct DenseIdMap<V> {
    dense: Vec<Option<V>>,
    overflow: BTreeMap<u64, V>,
    len: usize,
}

impl<V> Default for DenseIdMap<V> {
    fn default() -> Self {
        Self {
            dense: Vec::new(),
            overflow: BTreeMap::new(),
            len: 0,
        }
    }
}

impl<V> DenseIdMap<V> {
    #[inline]
    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    #[must_use]
    pub(crate) fn dense_len(&self) -> usize {
        self.dense.len()
    }

    #[inline]
    #[must_use]
    pub(crate) fn overflow_is_empty(&self) -> bool {
        self.overflow.is_empty()
    }

    #[inline]
    pub(crate) fn insert(&mut self, id: u64, value: V) -> Option<V> {
        if let Ok(idx) = usize::try_from(id) {
            if idx < MAX_DENSE {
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
    pub(crate) fn get(&self, id: &u64) -> Option<&V> {
        if (*id) < (MAX_DENSE as u64) {
            return self.dense.get(*id as usize).and_then(Option::as_ref);
        }
        self.overflow.get(id)
    }

    #[inline]
    #[must_use]
    pub(crate) fn get_mut(&mut self, id: &u64) -> Option<&mut V> {
        if (*id) < (MAX_DENSE as u64) {
            return self.dense.get_mut(*id as usize).and_then(Option::as_mut);
        }
        self.overflow.get_mut(id)
    }

    #[inline]
    #[must_use]
    pub(crate) fn contains_key(&self, id: &u64) -> bool {
        self.get(id).is_some()
    }

    #[inline]
    pub(crate) fn remove(&mut self, id: &u64) -> Option<V> {
        let prev = if (*id) < (MAX_DENSE as u64) {
            self.dense.get_mut(*id as usize).and_then(Option::take)
        } else {
            self.overflow.remove(id)
        };
        if prev.is_some() {
            self.len -= 1;
        }
        prev
    }

    pub(crate) fn clear(&mut self) {
        self.dense.clear();
        self.overflow.clear();
        self.len = 0;
    }
}
