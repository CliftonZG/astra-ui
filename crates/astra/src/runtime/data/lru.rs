//! Bounded least-recently-used cache (inspired by Freya's `tiny-cache`).
//!
//! Eviction scans for the oldest tick, so it is `O(n)` per eviction: meant for small caches
//! (tens to a few thousand entries), not huge ones.

use std::collections::HashMap;
use std::hash::Hash;

/// Fixed-capacity LRU map; inserting past capacity evicts the least recently used entry.
#[derive(Debug, Clone)]
pub struct LruCache<K, V> {
    capacity: usize,
    tick: u64,
    map: HashMap<K, (V, u64)>,
}

impl<K: Hash + Eq + Clone, V> LruCache<K, V> {
    /// Creates a cache holding at most `capacity` entries (minimum 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            map: HashMap::new(),
        }
    }

    /// Reads an entry and marks it most recently used.
    pub fn get(&mut self, key: &K) -> Option<&V> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(key).map(|e| {
            e.1 = t;
            &e.0
        })
    }

    /// Reads an entry without changing its recency.
    #[must_use]
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.map.get(key).map(|e| &e.0)
    }

    /// Mutably reads an entry without changing its recency.
    pub fn peek_mut(&mut self, key: &K) -> Option<&mut V> {
        self.map.get_mut(key).map(|e| &mut e.0)
    }

    /// Inserts or replaces `key`, returning the evicted `(key, value)` if capacity was exceeded.
    pub fn insert(&mut self, key: K, value: V) -> Option<(K, V)> {
        let mut evicted = None;
        if !self.map.contains_key(&key) && self.map.len() >= self.capacity {
            let oldest = self
                .map
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| k.clone());
            if let Some(old) = oldest {
                evicted = self.map.remove_entry(&old).map(|(k, (v, _))| (k, v));
            }
        }
        self.tick += 1;
        self.map.insert(key, (value, self.tick));
        evicted
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        self.map.remove(key).map(|(v, _)| v)
    }

    /// Iterates entries mutably without changing recency.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> {
        self.map.iter_mut().map(|(k, (v, _))| (k, v))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used_and_get_refreshes_recency() {
        let mut c = LruCache::new(2);
        assert!(c.insert("a", 1).is_none());
        assert!(c.insert("b", 2).is_none());
        assert_eq!(c.get(&"a"), Some(&1)); // "b" is now oldest
        assert_eq!(c.insert("c", 3), Some(("b", 2)));
        assert!(c.peek(&"b").is_none());
        assert_eq!(c.peek(&"a"), Some(&1));
        // Replacing an existing key never evicts.
        assert!(c.insert("a", 10).is_none());
        assert_eq!((c.len(), c.peek(&"a")), (2, Some(&10)));
        assert_eq!(c.remove(&"c"), Some(3));
    }
}
