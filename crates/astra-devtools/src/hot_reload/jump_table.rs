//! Lock-free atomic function-pointer jump table for Astra's custom Tier 2 hot-patch engine.
//!
//! Hot UI/render paths read slots with a single `Ordering::Acquire` load (zero mutexes, zero
//! allocations). The out-of-process patch loader updates slots with `Ordering::Release` after
//! a new patch library is loaded and kept alive in memory.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

/// Lock-free handle to a single patchable symbol slot.
#[derive(Debug, Clone)]
pub struct JumpSlot {
    addr: Arc<AtomicUsize>,
}

impl JumpSlot {
    /// Creates a slot initialized to `initial_addr` (e.g. `my_fn as usize`).
    #[must_use]
    pub fn new(initial_addr: usize) -> Self {
        Self {
            addr: Arc::new(AtomicUsize::new(initial_addr)),
        }
    }

    /// Reads the currently active target address with `Acquire` ordering.
    #[must_use]
    pub fn load(&self) -> usize {
        self.addr.load(Ordering::Acquire)
    }

    /// Atomically swaps the active target address with `Release` ordering.
    ///
    /// Returns the previously active address.
    pub fn swap(&self, next_addr: usize) -> usize {
        self.addr.swap(next_addr, Ordering::Release)
    }
}

/// Registry mapping stable symbol names to lock-free [`JumpSlot`] entries.
#[derive(Debug, Default)]
pub struct JumpTable {
    slots: RwLock<BTreeMap<String, JumpSlot>>,
    generation: AtomicUsize,
}

impl JumpTable {
    /// Creates an empty jump table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `symbol` with `initial_addr` if absent, returning its lock-free [`JumpSlot`].
    pub fn register(&self, symbol: impl Into<String>, initial_addr: usize) -> JumpSlot {
        let name = symbol.into();
        let mut guard = self
            .slots
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .entry(name)
            .or_insert_with(|| JumpSlot::new(initial_addr))
            .clone()
    }

    /// Returns the [`JumpSlot`] for `symbol`, if registered.
    #[must_use]
    pub fn slot(&self, symbol: &str) -> Option<JumpSlot> {
        let guard = self
            .slots
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.get(symbol).cloned()
    }

    /// Atomically updates all matching symbols and increments the table generation.
    ///
    /// Returns the number of registered slots actually updated.
    pub fn apply_patch<'a>(&self, updates: impl IntoIterator<Item = (&'a str, usize)>) -> usize {
        let guard = self
            .slots
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut patched = 0usize;
        for (name, next_addr) in updates {
            if let Some(slot) = guard.get(name) {
                slot.swap(next_addr);
                patched += 1;
            }
        }
        if patched > 0 {
            self.generation.fetch_add(1, Ordering::Release);
        }
        patched
    }

    /// Returns the number of non-empty patch generations applied so far.
    #[must_use]
    pub fn generation(&self) -> usize {
        self.generation.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fn_v1(x: i32) -> i32 {
        x + 1
    }

    fn fn_v2(x: i32) -> i32 {
        x * 10
    }

    #[test]
    fn jump_table_swaps_function_addresses_atomically_without_locks() {
        let table = JumpTable::new();
        let slot = table.register("view::counter", fn_v1 as *const () as usize);
        assert_eq!(table.generation(), 0);
        assert_eq!(slot.load(), fn_v1 as *const () as usize);

        let count = table.apply_patch([
            ("view::counter", fn_v2 as *const () as usize),
            ("view::missing", 0x1234),
        ]);
        assert_eq!(count, 1);
        assert_eq!(table.generation(), 1);
        assert_eq!(slot.load(), fn_v2 as *const () as usize);

        // Verify calling through the swapped slot executes v2.
        let addr = table.slot("view::counter").expect("slot present").load();
        let f: fn(i32) -> i32 = unsafe { std::mem::transmute(addr) };
        assert_eq!(f(4), 40);
    }
}
