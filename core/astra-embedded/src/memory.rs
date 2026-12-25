//! Strict memory budget enforcement and stack/static partial draw buffers.

/// Returned when a reservation exceeds a configured [`MemoryBudget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationError {
    pub requested: usize,
    pub available: usize,
}

/// Explicit byte-level memory budget tracker for resource-constrained targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryBudget {
    max_bytes: usize,
    used_bytes: usize,
    peak_bytes: usize,
}

impl MemoryBudget {
    #[must_use]
    pub const fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            used_bytes: 0,
            peak_bytes: 0,
        }
    }

    pub fn try_reserve(&mut self, bytes: usize) -> Result<(), AllocationError> {
        let remaining = self.remaining_bytes();
        if bytes > remaining {
            return Err(AllocationError {
                requested: bytes,
                available: remaining,
            });
        }
        self.used_bytes += bytes;
        if self.used_bytes > self.peak_bytes {
            self.peak_bytes = self.used_bytes;
        }
        Ok(())
    }

    pub fn release(&mut self, bytes: usize) {
        self.used_bytes = self.used_bytes.saturating_sub(bytes);
    }

    #[must_use]
    pub const fn used_bytes(&self) -> usize {
        self.used_bytes
    }

    #[must_use]
    pub const fn peak_bytes(&self) -> usize {
        self.peak_bytes
    }

    #[must_use]
    pub const fn remaining_bytes(&self) -> usize {
        self.max_bytes.saturating_sub(self.used_bytes)
    }
}

/// Fixed-size compile-time partial strip buffer requiring zero heap allocation.
pub struct StaticDrawBuffer<const N: usize> {
    data: [u8; N],
}

impl<const N: usize> Default for StaticDrawBuffer<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> StaticDrawBuffer<N> {
    #[must_use]
    pub const fn new() -> Self {
        Self { data: [0u8; N] }
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        &self.data
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.data
    }
}
