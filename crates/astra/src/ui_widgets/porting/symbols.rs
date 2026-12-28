//! Open/Closed **Cross-OS Symbol Aliasing** (`SymbolResolver` & `CrossOsSymbolMap`).
//!
//! Ported macOS/iOS apps reference SF Symbols (`"gearshape"`, `"magnifyingglass"`),
//! Android apps reference Material Symbols (`"settings"`, `"search"`), and Windows
//! apps reference Segoe Fluent Icons (`"Setting"`, `"Find"`). `CrossOsSymbolMap`
//! normalizes all of them to canonical Astra semantic icons while remaining open
//! to custom icon pack aliases via [`CrossOsSymbolMap::register_alias`].

use std::collections::BTreeMap;

/// Open/Closed trait for mapping platform-specific icon names to canonical Astra keys.
pub trait SymbolResolver {
    fn resolve<'a>(&'a self, foreign_name: &'a str) -> &'a str;
}

/// Extensible dictionary mapping SF Symbols, Material Symbols, and Segoe Fluent Icons
/// to canonical Astra icon identifiers.
#[derive(Debug, Clone)]
pub struct CrossOsSymbolMap {
    aliases: BTreeMap<String, String>,
}

impl Default for CrossOsSymbolMap {
    fn default() -> Self {
        Self::with_standard_os_aliases()
    }
}

impl CrossOsSymbolMap {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            aliases: BTreeMap::new(),
        }
    }

    /// Pre-loads common SF Symbol (Apple), Material (Android), and Segoe Fluent (Windows) mappings.
    #[must_use]
    pub fn with_standard_os_aliases() -> Self {
        let mut map = Self::empty();
        let pairs = [
            // Apple SF Symbols -> canonical
            ("gearshape", "settings"),
            ("gearshape.fill", "settings"),
            ("magnifyingglass", "search"),
            ("plus.circle", "add"),
            ("trash", "delete"),
            ("folder", "folder"),
            ("doc.text", "document"),
            ("square.and.arrow.up", "share"),
            ("chevron.left", "back"),
            ("chevron.right", "forward"),
            ("wifi", "wifi"),
            ("bell", "notifications"),
            ("person.crop.circle", "account"),
            ("sidebar.left", "sidebar"),
            // Windows Segoe Fluent / WinUI -> canonical
            ("Setting", "settings"),
            ("Find", "search"),
            ("Add", "add"),
            ("Delete", "delete"),
            ("Folder", "folder"),
            ("Document", "document"),
            ("Share", "share"),
            ("Back", "back"),
            ("Forward", "forward"),
            ("GlobalNavButton", "sidebar"),
            // Android Material Symbols -> canonical
            ("tune", "settings"),
            ("search", "search"),
            ("add", "add"),
            ("delete_outline", "delete"),
            ("arrow_back", "back"),
            ("arrow_forward", "forward"),
            ("menu", "sidebar"),
            ("notifications", "notifications"),
            ("account_circle", "account"),
        ];
        for (foreign, canonical) in pairs {
            map.register_alias(foreign, canonical);
        }
        map
    }

    /// Registers a custom platform or app-specific symbol alias (OCP extension point).
    pub fn register_alias(
        &mut self,
        foreign_name: impl Into<String>,
        canonical_name: impl Into<String>,
    ) {
        self.aliases
            .insert(foreign_name.into(), canonical_name.into());
    }
}

impl SymbolResolver for CrossOsSymbolMap {
    fn resolve<'a>(&'a self, foreign_name: &'a str) -> &'a str {
        self.aliases
            .get(foreign_name)
            .map_or(foreign_name, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_map_normalizes_sf_material_and_segoe_names() {
        let mut map = CrossOsSymbolMap::with_standard_os_aliases();
        assert_eq!(map.resolve("gearshape"), "settings");
        assert_eq!(map.resolve("Setting"), "settings");
        assert_eq!(map.resolve("tune"), "settings");
        assert_eq!(map.resolve("magnifyingglass"), "search");
        assert_eq!(map.resolve("Find"), "search");

        // Open for extension without modifying the map's core logic
        map.register_alias("oxygen.zen_mode", "focus");
        assert_eq!(map.resolve("oxygen.zen_mode"), "focus");
        assert_eq!(map.resolve("unknown_icon"), "unknown_icon");
    }
}
