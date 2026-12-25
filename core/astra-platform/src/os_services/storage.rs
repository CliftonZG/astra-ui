//! Cross-platform key-value preferences storage port with typed JSON helpers.

use serde::{de::DeserializeOwned, Serialize};
use std::collections::BTreeMap;

/// Backend-agnostic key-value store for user preferences, settings, and lightweight app state.
///
/// Desktop adapters typically persist to a JSON/TOML config file; mobile adapters wrap
/// `SharedPreferences` (Android) or `UserDefaults` (iOS); web adapters wrap `localStorage`.
pub trait KeyValueStoragePort {
    fn get_string(&self, key: &str) -> Option<String>;
    fn set_string(&mut self, key: &str, value: &str);
    fn remove(&mut self, key: &str) -> Option<String>;
    fn keys(&self) -> Vec<String>;

    /// Reads and deserializes a JSON value stored under `key`.
    fn get_json<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let raw = self.get_string(key)?;
        serde_json::from_str(&raw).ok()
    }

    /// Serializes `value` as JSON and writes it under `key`.
    fn set_json<T: Serialize>(&mut self, key: &str, value: &T) -> Result<(), String> {
        let raw =
            serde_json::to_string(value).map_err(|e| format!("storage serialize failed: {e}"))?;
        self.set_string(key, &raw);
        Ok(())
    }
}

/// Deterministic in-memory [`KeyValueStoragePort`] for tests, previews, and ephemeral sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryKeyValueStorage {
    entries: BTreeMap<String, String>,
}

impl MemoryKeyValueStorage {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

impl KeyValueStoragePort for MemoryKeyValueStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.entries.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: &str) {
        self.entries.insert(key.to_owned(), value.to_owned());
    }

    fn remove(&mut self, key: &str) -> Option<String> {
        self.entries.remove(key)
    }

    fn keys(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Prefs {
        theme: String,
        font_size: u16,
    }

    #[test]
    fn memory_storage_roundtrips_strings_and_json() {
        let mut store = MemoryKeyValueStorage::new();
        assert!(store.is_empty());

        store.set_string("locale", "en-SG");
        assert_eq!(store.get_string("locale").as_deref(), Some("en-SG"));

        let prefs = Prefs {
            theme: "dark".into(),
            font_size: 14,
        };
        store.set_json("prefs", &prefs).expect("serialize prefs");
        assert_eq!(store.get_json::<Prefs>("prefs"), Some(prefs));
        assert_eq!(store.keys(), vec!["locale", "prefs"]);

        assert_eq!(store.remove("locale").as_deref(), Some("en-SG"));
        assert_eq!(store.len(), 1);
        store.clear();
        assert!(store.is_empty());
    }
}
