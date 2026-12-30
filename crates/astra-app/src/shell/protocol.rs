//! Custom URI scheme / deep-link registry for `astra-app`, inspired by Tauri's custom protocols.
//!
//! Lets apps register handlers for schemes like `astra://...` or `myapp://...` cleanly with
//! case-insensitive scheme matching and zero external dependencies.

use std::collections::BTreeMap;

/// Handler invoked when a custom URI matching the registered scheme is received.
pub type ProtocolHandler = Box<dyn FnMut(&str) -> Result<Vec<u8>, String> + 'static>;

/// Registry mapping lowercase URI schemes (e.g. `"astra"`) to custom handlers.
#[derive(Default)]
pub struct ProtocolRegistry {
    handlers: BTreeMap<String, ProtocolHandler>,
}

impl ProtocolRegistry {
    /// Creates an empty protocol registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a handler for `scheme` (case-insensitive, trailing `:` or `://` stripped).
    pub fn register(
        &mut self,
        scheme: impl AsRef<str>,
        handler: impl FnMut(&str) -> Result<Vec<u8>, String> + 'static,
    ) {
        let key = normalize_scheme(scheme.as_ref());
        self.handlers.insert(key, Box::new(handler));
    }

    /// Returns `true` if a handler is registered for `scheme`.
    #[must_use]
    pub fn contains(&self, scheme: &str) -> bool {
        self.handlers.contains_key(&normalize_scheme(scheme))
    }

    /// Dispatches a full URI (e.g. `"astra://assets/logo.png"`) to its matching handler.
    ///
    /// Returns `None` if the URI has no scheme or no handler is registered for it.
    pub fn dispatch(&mut self, uri: &str) -> Option<Result<Vec<u8>, String>> {
        let (scheme, _) = uri.split_once("://")?;
        let key = normalize_scheme(scheme);
        let handler = self.handlers.get_mut(&key)?;
        Some(handler(uri))
    }

    /// Returns the number of registered protocol schemes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    /// Returns `true` if no protocols are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

fn normalize_scheme(raw: &str) -> String {
    raw.trim()
        .trim_end_matches("://")
        .trim_end_matches(':')
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_registry_normalizes_schemes_and_dispatches_uris() {
        let mut reg = ProtocolRegistry::new();
        reg.register("Astra://", |uri| Ok(format!("handled:{uri}").into_bytes()));

        assert!(reg.contains("astra"));
        assert!(reg.contains("ASTRA:"));
        assert_eq!(reg.len(), 1);

        let res = reg
            .dispatch("astra://open/settings")
            .expect("handler found");
        assert_eq!(res.unwrap(), b"handled:astra://open/settings");
        assert!(reg.dispatch("https://example.com").is_none());
        assert!(reg.dispatch("not-a-uri").is_none());
    }
}
