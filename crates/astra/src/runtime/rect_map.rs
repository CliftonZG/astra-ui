//! Generation-stamped dense ID-to-`Rect` map for zero-allocation per-frame geometry diffing.
//!
//! Node IDs in Astra start at `1` and grow densely, so storing slots in a flat `Vec<(u32, Rect)>`
//! turns per-frame lookups, inserts, and `clear()` into O(1) operations with no heap churn.
//! Rare sparse IDs `>= DENSE_LIMIT` fall back transparently to a `BTreeMap`.

use astra_render::Rect;
use std::collections::BTreeMap;

/// Maximum node ID stored in the flat dense vector before overflowing to `BTreeMap`.
const DENSE_LIMIT: usize = 262_144;

/// Reusable ID-to-`Rect` map with O(1) generation-based `clear()`.
#[derive(Debug, Clone)]
pub(crate) struct RectMap {
    dense: Vec<(u32, Rect)>,
    gen: u32,
    len: usize,
    overflow: BTreeMap<u64, Rect>,
}

impl Default for RectMap {
    fn default() -> Self {
        Self::new()
    }
}

impl RectMap {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            dense: Vec::new(),
            gen: 1,
            len: 0,
            overflow: BTreeMap::new(),
        }
    }

    /// Clears all entries in O(1) while keeping the dense backing allocation warm.
    pub(crate) fn clear(&mut self) {
        self.overflow.clear();
        self.len = 0;
        if self.gen == u32::MAX {
            self.dense.fill((0, Rect::default()));
            self.gen = 1;
        } else {
            self.gen += 1;
        }
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[allow(dead_code)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn insert(&mut self, id: u64, rect: Rect) {
        if let Ok(idx) = usize::try_from(id) {
            if idx < DENSE_LIMIT {
                if idx >= self.dense.len() {
                    self.dense.resize(idx + 1, (0, Rect::default()));
                }
                let slot = &mut self.dense[idx];
                if slot.0 != self.gen {
                    self.len += 1;
                    slot.0 = self.gen;
                }
                slot.1 = rect;
                return;
            }
        }
        if self.overflow.insert(id, rect).is_none() {
            self.len += 1;
        }
    }

    #[must_use]
    pub(crate) fn get(&self, id: &u64) -> Option<&Rect> {
        if let Ok(idx) = usize::try_from(*id) {
            if idx < DENSE_LIMIT {
                return self
                    .dense
                    .get(idx)
                    .filter(|(tag, _)| *tag == self.gen)
                    .map(|(_, rect)| rect);
            }
        }
        self.overflow.get(id)
    }

    #[must_use]
    pub(crate) fn get_val(&self, id: u64) -> Option<Rect> {
        self.get(&id).copied()
    }

    #[must_use]
    pub(crate) fn get_mut(&mut self, id: &u64) -> Option<&mut Rect> {
        if let Ok(idx) = usize::try_from(*id) {
            if idx < DENSE_LIMIT {
                let gen = self.gen;
                return self
                    .dense
                    .get_mut(idx)
                    .filter(|(tag, _)| *tag == gen)
                    .map(|(_, rect)| rect);
            }
        }
        self.overflow.get_mut(id)
    }

    /// Iterates all live `(id, rect)` pairs in ascending ID order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (u64, Rect)> + '_ {
        let gen = self.gen;
        let dense_iter = self
            .dense
            .iter()
            .enumerate()
            .filter(move |(_, (tag, _))| *tag == gen)
            .map(|(idx, (_, rect))| (idx as u64, *rect));
        let overflow_iter = self.overflow.iter().map(|(&id, &rect)| (id, rect));
        dense_iter.chain(overflow_iter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_insert_overwrite_clear_and_iter() {
        let mut map = RectMap::new();
        assert!(map.is_empty());

        let r1 = Rect::new(1.0, 2.0, 3.0, 4.0);
        let r2 = Rect::new(10.0, 20.0, 30.0, 40.0);
        map.insert(1, r1);
        map.insert(4, r2);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&1), Some(&r1));
        assert_eq!(map.get(&2), None);
        assert_eq!(map.get_val(4), Some(r2));

        let r1_new = Rect::new(5.0, 6.0, 7.0, 8.0);
        map.insert(1, r1_new);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&1), Some(&r1_new));

        if let Some(r) = map.get_mut(&4) {
            r.x = 99.0;
        }
        assert_eq!(map.get(&4).map(|r| r.x), Some(99.0));

        let collected: Vec<_> = map.iter().collect();
        assert_eq!(collected.len(), 2);
        assert_eq!(collected[0].0, 1);
        assert_eq!(collected[1].0, 4);

        let cap = map.dense.capacity();
        map.clear();
        assert!(map.is_empty());
        assert_eq!(map.get(&1), None);
        assert_eq!(map.iter().count(), 0);
        assert!(map.dense.capacity() >= cap);
    }

    #[test]
    fn sparse_overflow_and_gen_wrap() {
        let mut map = RectMap::new();
        let sparse_id = DENSE_LIMIT as u64 + 7;
        let r = Rect::new(3.0, 4.0, 5.0, 6.0);
        map.insert(1, r);
        map.insert(sparse_id, r);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&sparse_id), Some(&r));

        map.gen = u32::MAX;
        map.clear();
        assert_eq!(map.gen, 1);
        assert!(map.is_empty());
        assert_eq!(map.get(&1), None);
        assert_eq!(map.get(&sparse_id), None);
    }
}
