//! Zero-dependency, 100%-safe collection primitives shared across Astra core crates.

mod dense_map;

pub use dense_map::{DenseIdMap, MAX_DENSE_ID};
