//! Cheaply cloneable, allocation-free string type for UI labels, inspired by GPUI's `SharedString`.
//!
//! Static string literals (`"Save"`, `"Settings"`, icon names) allocate **0 bytes**, while
//! dynamically formatted strings are stored in an `Arc<str>` for `O(1)` cloning across frames.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Borrow;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;

/// Immutable string optimized for UI labels (`Static` = zero alloc, `Owned` = `O(1)` clone).
#[derive(Clone)]
pub enum SharedString {
    Static(&'static str),
    Owned(Arc<str>),
}

impl SharedString {
    /// Wraps a `&'static str` with zero heap allocation.
    #[must_use]
    pub const fn new_static(s: &'static str) -> Self {
        Self::Static(s)
    }

    /// Returns the underlying string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Static(s) => s,
            Self::Owned(s) => s.as_ref(),
        }
    }
}

impl Default for SharedString {
    fn default() -> Self {
        Self::Static("")
    }
}

impl Deref for SharedString {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<str> for SharedString {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for SharedString {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for SharedString {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for SharedString {}

impl PartialEq<&str> for SharedString {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl PartialEq<str> for SharedString {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialOrd for SharedString {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SharedString {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for SharedString {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

impl fmt::Debug for SharedString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl fmt::Display for SharedString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for SharedString {
    fn from(s: &'static str) -> Self {
        Self::Static(s)
    }
}

impl From<String> for SharedString {
    fn from(s: String) -> Self {
        if s.is_empty() {
            Self::Static("")
        } else {
            Self::Owned(Arc::from(s))
        }
    }
}

impl From<Arc<str>> for SharedString {
    fn from(s: Arc<str>) -> Self {
        Self::Owned(s)
    }
}

impl Serialize for SharedString {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for SharedString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_string_equality_clone_and_serde() {
        let a = SharedString::from("Save");
        let b = SharedString::from("Save".to_string());
        assert_eq!(a, b);
        assert_eq!(a.as_str(), "Save");
        assert!(matches!(a, SharedString::Static("Save")));
        assert!(matches!(
            SharedString::from(String::new()),
            SharedString::Static("")
        ));

        let c = b.clone();
        assert_eq!(b, c);
        if let (SharedString::Owned(arc_b), SharedString::Owned(arc_c)) = (&b, &c) {
            assert!(Arc::ptr_eq(arc_b, arc_c), "cloning Owned must share Arc");
        } else {
            panic!("expected Owned variant");
        }

        let json = serde_json::to_string(&a).unwrap();
        let decoded: SharedString = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, a);
    }
}
