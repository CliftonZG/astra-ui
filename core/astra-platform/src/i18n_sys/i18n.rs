//! Internationalization primitives: locales, layout direction, resource keys, and string catalogs.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

/// Text and UI layout flow direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LayoutDirection {
    #[default]
    Ltr,
    Rtl,
}

impl LayoutDirection {
    /// Returns `true` when layout flows right-to-left.
    pub fn is_rtl(self) -> bool {
        matches!(self, Self::Rtl)
    }
}

/// Normalized BCP-47-inspired locale identifier (`language[-Script][-REGION]`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Locale {
    pub language: String,
    pub script: Option<String>,
    pub region: Option<String>,
}

impl Locale {
    /// Creates a locale with a normalized language subtag and optional region subtag.
    pub fn new(language: impl Into<String>, region: Option<impl Into<String>>) -> Self {
        Self::with_script(language, None::<String>, region)
    }

    /// Creates a locale with normalized language, optional script, and optional region subtags.
    pub fn with_script(
        language: impl Into<String>,
        script: Option<impl Into<String>>,
        region: Option<impl Into<String>>,
    ) -> Self {
        let language = language.into().trim().to_ascii_lowercase();
        let script = script
            .map(|s| normalize_script(&s.into()))
            .filter(|s| !s.is_empty());
        let region = region
            .map(|r| r.into().trim().to_ascii_uppercase())
            .filter(|r| !r.is_empty());
        Self {
            language,
            script,
            region,
        }
    }

    /// Parses a locale tag such as `"en"`, `"en-US"`, `"en_SG"`, or `"zh-Hans-CN"`.
    pub fn parse(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut parts = trimmed.split(['-', '_']).filter(|p| !p.is_empty());
        let language = parts.next()?.to_ascii_lowercase();
        if language.is_empty() {
            return None;
        }

        let mut script = None;
        let mut region = None;
        for part in parts {
            if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) && script.is_none()
            {
                script = Some(normalize_script(part));
            } else if region.is_none() {
                region = Some(part.to_ascii_uppercase());
            }
        }
        Some(Self {
            language,
            script,
            region,
        })
    }

    /// Formats the canonical hyphen-delimited locale tag.
    pub fn tag(&self) -> String {
        let mut out = self.language.clone();
        if let Some(script) = &self.script {
            out.push('-');
            out.push_str(script);
        }
        if let Some(region) = &self.region {
            out.push('-');
            out.push_str(region);
        }
        out
    }

    /// Returns the default [`LayoutDirection`] for this locale's language.
    pub fn layout_direction(&self) -> LayoutDirection {
        match self.language.as_str() {
            "ar" | "he" | "iw" | "fa" | "ur" | "yi" | "ji" | "ps" | "sd" | "ug" | "dv" | "ku" => {
                LayoutDirection::Rtl
            }
            _ => LayoutDirection::Ltr,
        }
    }

    /// Returns the lookup fallback chain from most-specific to base language.
    pub fn fallback_chain(&self) -> Vec<Locale> {
        let mut chain = Vec::with_capacity(4);
        chain.push(self.clone());
        if self.script.is_some() && self.region.is_some() {
            chain.push(Locale {
                language: self.language.clone(),
                script: self.script.clone(),
                region: None,
            });
            chain.push(Locale {
                language: self.language.clone(),
                script: None,
                region: self.region.clone(),
            });
        }
        if self.script.is_some() || self.region.is_some() {
            chain.push(Locale {
                language: self.language.clone(),
                script: None,
                region: None,
            });
        }
        chain
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.tag())
    }
}

fn normalize_script(raw: &str) -> String {
    let mut chars = raw.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(raw.len());
    out.push(first.to_ascii_uppercase());
    for ch in chars {
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// Strongly typed key referencing a localized string resource.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ResourceKey(pub String);

impl ResourceKey {
    /// Creates a new [`ResourceKey`].
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// Returns the key string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ResourceKey {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for ResourceKey {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for ResourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Mismatch between placeholders in a translation and the catalog's default locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderMismatch {
    pub locale: Locale,
    pub key: ResourceKey,
    pub missing: Vec<String>,
    pub extra: Vec<String>,
}

/// Extracts sorted, unique `{placeholder}` names from a message template.
pub fn placeholder_names(template: &str) -> Vec<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            break;
        };
        let name = &after_open[..close];
        if !name.is_empty() && !name.contains('{') {
            names.insert(name.to_owned());
        }
        rest = &after_open[close + 1..];
    }
    names.into_iter().collect()
}

/// In-memory localized string catalog with fallback chains and `{key}` interpolation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringCatalog {
    default_locale: Locale,
    entries: HashMap<Locale, HashMap<ResourceKey, String>>,
}

impl StringCatalog {
    /// Creates an empty catalog falling back to `default_locale`.
    pub fn new(default_locale: Locale) -> Self {
        Self {
            default_locale,
            entries: HashMap::new(),
        }
    }

    /// Returns the catalog's fallback default locale.
    pub fn default_locale(&self) -> &Locale {
        &self.default_locale
    }

    /// Inserts or replaces a localized string for `locale` and `key`.
    pub fn insert(
        &mut self,
        locale: Locale,
        key: impl Into<ResourceKey>,
        value: impl Into<String>,
    ) {
        self.entries
            .entry(locale)
            .or_default()
            .insert(key.into(), value.into());
    }

    /// Resolves the raw template string for `key` using `locale`'s fallback chain,
    /// then the catalog's default locale fallback chain.
    pub fn lookup(&self, locale: &Locale, key: &ResourceKey) -> Option<&str> {
        for candidate in locale.fallback_chain() {
            if let Some(found) = self.entries.get(&candidate).and_then(|m| m.get(key)) {
                return Some(found.as_str());
            }
        }
        if locale != &self.default_locale {
            for candidate in self.default_locale.fallback_chain() {
                if let Some(found) = self.entries.get(&candidate).and_then(|m| m.get(key)) {
                    return Some(found.as_str());
                }
            }
        }
        None
    }

    /// Resolves `key` using the first matching locale in `locales`, then `default_locale`.
    pub fn lookup_in_locales(&self, locales: &[Locale], key: &ResourceKey) -> Option<&str> {
        for locale in locales {
            for candidate in locale.fallback_chain() {
                if let Some(found) = self.entries.get(&candidate).and_then(|m| m.get(key)) {
                    return Some(found.as_str());
                }
            }
        }
        for candidate in self.default_locale.fallback_chain() {
            if let Some(found) = self.entries.get(&candidate).and_then(|m| m.get(key)) {
                return Some(found.as_str());
            }
        }
        None
    }

    /// Resolves `key` for `locale` and replaces `{placeholder}` tokens using `args`.
    /// Unknown placeholders are preserved verbatim.
    pub fn format(
        &self,
        locale: &Locale,
        key: &ResourceKey,
        args: &[(&str, &str)],
    ) -> Option<String> {
        let template = self.lookup(locale, key)?;
        Some(interpolate(template, args))
    }

    /// Resolves `key` across ordered `locales` and replaces `{placeholder}` tokens.
    pub fn format_in_locales(
        &self,
        locales: &[Locale],
        key: &ResourceKey,
        args: &[(&str, &str)],
    ) -> Option<String> {
        let template = self.lookup_in_locales(locales, key)?;
        Some(interpolate(template, args))
    }

    /// Compares `{placeholder}` tokens in every non-default translation against `default_locale`.
    pub fn validate_placeholders(&self) -> Vec<PlaceholderMismatch> {
        let Some(defaults) = self.entries.get(&self.default_locale) else {
            return Vec::new();
        };
        let mut mismatches = Vec::new();
        for (locale, map) in &self.entries {
            if locale == &self.default_locale {
                continue;
            }
            for (key, value) in map {
                let Some(default_value) = defaults.get(key) else {
                    continue;
                };
                let expected = placeholder_names(default_value);
                let actual = placeholder_names(value);
                let missing: Vec<String> = expected
                    .iter()
                    .filter(|name| !actual.contains(name))
                    .cloned()
                    .collect();
                let extra: Vec<String> = actual
                    .iter()
                    .filter(|name| !expected.contains(name))
                    .cloned()
                    .collect();
                if !missing.is_empty() || !extra.is_empty() {
                    mismatches.push(PlaceholderMismatch {
                        locale: locale.clone(),
                        key: key.clone(),
                        missing,
                        extra,
                    });
                }
            }
        }
        mismatches.sort_by(|a, b| a.locale.cmp(&b.locale).then_with(|| a.key.cmp(&b.key)));
        mismatches
    }

    /// Replaces all entries for `locale` with `entries` (removing deleted keys).
    pub fn replace_locale(&mut self, locale: Locale, entries: HashMap<ResourceKey, String>) {
        if entries.is_empty() {
            self.entries.remove(&locale);
        } else {
            self.entries.insert(locale, entries);
        }
    }

    /// Returns the number of registered locales.
    pub fn locale_count(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no strings have been inserted.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('}') {
            let name = &after_open[..close];
            if let Some((_, value)) = args.iter().find(|(k, _)| *k == name) {
                out.push_str(value);
            } else {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
            rest = &after_open[close + 1..];
        } else {
            out.push('{');
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_parse_normalize_and_fallback_chain() {
        let loc = Locale::parse("zh_hans_SG").expect("valid locale");
        assert_eq!(loc.language, "zh");
        assert_eq!(loc.script.as_deref(), Some("Hans"));
        assert_eq!(loc.region.as_deref(), Some("SG"));
        assert_eq!(loc.tag(), "zh-Hans-SG");
        assert_eq!(loc.layout_direction(), LayoutDirection::Ltr);

        let chain: Vec<String> = loc.fallback_chain().into_iter().map(|l| l.tag()).collect();
        assert_eq!(chain, vec!["zh-Hans-SG", "zh-Hans", "zh-SG", "zh"]);
        assert!(Locale::parse("   ").is_none());
    }

    #[test]
    fn layout_direction_detects_rtl_languages() {
        let ar = Locale::parse("ar-SA").expect("valid arabic locale");
        let he = Locale::parse("he").expect("valid hebrew locale");
        let en = Locale::parse("en-US").expect("valid english locale");
        assert!(ar.layout_direction().is_rtl());
        assert!(he.layout_direction().is_rtl());
        assert!(!en.layout_direction().is_rtl());
    }

    #[test]
    fn catalog_resolves_fallback_chain_and_default_locale() {
        let en = Locale::parse("en").unwrap();
        let en_sg = Locale::parse("en-SG").unwrap();
        let fr_ca = Locale::parse("fr-CA").unwrap();
        let fr = Locale::parse("fr").unwrap();

        let mut catalog = StringCatalog::new(en.clone());
        let greeting = ResourceKey::from("greeting");
        let farewell = ResourceKey::from("farewell");
        let only_default = ResourceKey::from("only_default");

        catalog.insert(en, greeting.clone(), "Hello");
        catalog.insert(en_sg.clone(), greeting.clone(), "Eh hello");
        catalog.insert(fr, farewell.clone(), "Au revoir");
        catalog.insert(
            Locale::parse("en").unwrap(),
            only_default.clone(),
            "Fallback",
        );

        assert_eq!(catalog.lookup(&en_sg, &greeting), Some("Eh hello"));
        assert_eq!(catalog.lookup(&fr_ca, &farewell), Some("Au revoir"));
        assert_eq!(catalog.lookup(&fr_ca, &only_default), Some("Fallback"));
        assert_eq!(catalog.lookup(&fr_ca, &ResourceKey::from("missing")), None);
        assert_eq!(catalog.locale_count(), 3);
    }

    #[test]
    fn catalog_interpolates_keys_without_double_replacement() {
        let en = Locale::parse("en").unwrap();
        let mut catalog = StringCatalog::new(en.clone());
        let key = ResourceKey::new("welcome");
        catalog.insert(
            en.clone(),
            key.clone(),
            "Hi {name}, {count} items ({unknown}) {unclosed",
        );

        let rendered = catalog.format(&en, &key, &[("name", "{count}"), ("count", "3")]);
        assert_eq!(
            rendered.as_deref(),
            Some("Hi {count}, 3 items ({unknown}) {unclosed")
        );
    }
}
