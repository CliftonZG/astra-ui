//! Fast, zero-dependency, 100%-safe `u64`-keyed hash map with zero sparse-ID memory bloat.
//!
//! Uses a lightweight multiplicative hash (FxHash-style) tailored to dense or arbitrary `u64`
//! node IDs. Unlike a flat `Vec<Option<V>>`, memory scales strictly with live entries even when
//! keyed apps churn through large ID ranges. Not DoS-resistant — intended only for internal
//! framework-generated node IDs.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

const MIX: u64 = 0x517c_c1b7_2722_0a95;

/// Minimal multiplicative hasher specialized for internal `u64` node IDs.
#[derive(Default)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(MIX);
        }
        self.0 = h;
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(MIX);
    }
}

/// `HashMap` keyed by internal `u64` node IDs using [`IdHasher`].
pub type IdMap<V> = HashMap<u64, V, BuildHasherDefault<IdHasher>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_map_handles_dense_and_sparse_ids() {
        let mut map = IdMap::default();
        map.insert(1, "a");
        map.insert(u64::MAX - 3, "b");
        assert_eq!(map.get(&1), Some(&"a"));
        assert_eq!(map.get(&(u64::MAX - 3)), Some(&"b"));
        assert_eq!(map.get(&2), None);
        assert_eq!(map.len(), 2);
        map.clear();
        assert!(map.is_empty());
    }
}
