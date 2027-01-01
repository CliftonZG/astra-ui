//! Per-host resource environments, reactive string catalogs, and localized view helpers.
//!
//! Translation keys (`ResourceKey`) stay independent of domain reconciliation keys
//! (`.key(...)`) and hot-reload literal slots.

use astra_platform::{LayoutDirection, Locale, PluralForms, ResourceKey, StringCatalog};
use astra_widgets::{Text, ViewExt};
#[cfg(feature = "hot-reload")]
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Immutable snapshot of a [`StringCatalog`] tagged with a monotonic revision.
#[derive(Debug, Clone)]
pub struct CatalogSnapshot {
    pub revision: u64,
    pub catalog: Arc<StringCatalog>,
}

/// Thread-safe, atomically swapped string catalog shared by one or more hosts.
///
/// Reading grabs a cheap `Arc<StringCatalog>` clone and never holds a lock during
/// layout or paint. Writing bumps `revision` only when the catalog changes.
#[derive(Debug, Clone)]
pub struct SharedCatalog {
    inner: Arc<RwLock<CatalogSnapshot>>,
}

impl SharedCatalog {
    /// Wraps an existing [`StringCatalog`] starting at revision `0`.
    #[must_use]
    pub fn new(catalog: StringCatalog) -> Self {
        Self {
            inner: Arc::new(RwLock::new(CatalogSnapshot {
                revision: 0,
                catalog: Arc::new(catalog),
            })),
        }
    }

    /// Creates an empty shared catalog defaulting to `default_locale`.
    #[must_use]
    pub fn empty(default_locale: Locale) -> Self {
        Self::new(StringCatalog::new(default_locale))
    }

    /// Returns a lock-free snapshot clone for the duration of a frame.
    #[must_use]
    pub fn snapshot(&self) -> CatalogSnapshot {
        self.inner.read().expect("catalog lock poisoned").clone()
    }

    /// Returns the monotonic revision incremented on every distinct update.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.inner.read().expect("catalog lock poisoned").revision
    }

    /// Atomically replaces the active catalog. Returns the resulting revision.
    /// Leaves the revision unchanged if `next` equals the current catalog.
    pub fn replace(&self, next: StringCatalog) -> u64 {
        let mut guard = self.inner.write().expect("catalog lock poisoned");
        if *guard.catalog == next {
            return guard.revision;
        }
        guard.revision = guard.revision.wrapping_add(1);
        guard.catalog = Arc::new(next);
        guard.revision
    }

    /// Clones the current catalog, applies `mutate`, and swaps it in if changed.
    pub fn update(&self, mutate: impl FnOnce(&mut StringCatalog)) -> u64 {
        let mut guard = self.inner.write().expect("catalog lock poisoned");
        let mut next = (*guard.catalog).clone();
        mutate(&mut next);
        if *guard.catalog == next {
            return guard.revision;
        }
        guard.revision = guard.revision.wrapping_add(1);
        guard.catalog = Arc::new(next);
        guard.revision
    }

    /// Parses a flat JSON object (`{"dotted.key": "Value"}`) into `locale` and swaps
    /// the catalog atomically. On invalid JSON, the previous catalog remains active.
    pub fn load_json_locale(&self, locale: Locale, json: &str) -> Result<usize, String> {
        let mut guard = self.inner.write().expect("catalog lock poisoned");
        let mut next = (*guard.catalog).clone();
        let count = next.load_json_locale(locale, json)?;
        if *guard.catalog != next {
            guard.revision = guard.revision.wrapping_add(1);
            guard.catalog = Arc::new(next);
        }
        Ok(count)
    }

    /// Watches a flat JSON locale file via Astra's shared OS filesystem watcher.
    /// Valid saves atomically update `self`; malformed saves keep the last good catalog
    /// and record the diagnostic error on the returned watcher.
    #[cfg(feature = "hot-reload")]
    pub fn watch_json_locale(
        &self,
        locale: Locale,
        path: impl Into<std::path::PathBuf>,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<CatalogWatcher> {
        let path = path.into();
        let file =
            astra_devtools::LiveFile::watch(path.clone(), StringCatalog::parse_json_locale, wake)?;
        Ok(CatalogWatcher {
            path,
            locale,
            catalog: self.clone(),
            file,
            last_error: None,
        })
    }
}

/// Development-time watcher binding a JSON locale file to a [`SharedCatalog`].
#[cfg(feature = "hot-reload")]
pub struct CatalogWatcher {
    path: std::path::PathBuf,
    locale: Locale,
    catalog: SharedCatalog,
    file: astra_devtools::LiveFile<HashMap<ResourceKey, String>>,
    last_error: Option<String>,
}

#[cfg(feature = "hot-reload")]
impl CatalogWatcher {
    /// Applies any pending valid JSON save into the shared catalog.
    /// Returns `true` when the catalog revision changed.
    pub fn poll(&mut self) -> bool {
        let Some(update) = self.file.take() else {
            return false;
        };
        match update {
            Ok(entries) => {
                self.last_error = None;
                let before = self.catalog.revision();
                let locale = self.locale.clone();
                let after = self.catalog.update(|catalog| {
                    for (key, value) in entries {
                        catalog.insert(locale.clone(), key, value);
                    }
                });
                after != before
            }
            Err(error) => {
                self.last_error = Some(error);
                false
            }
        }
    }

    /// Returns the most recent parse/IO error, keeping the previous valid catalog active.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Returns the watched file path.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

/// Per-host locale chain, layout direction, density, and reactive catalog handle.
#[derive(Debug, Clone)]
pub struct ResourceEnv {
    /// Ordered locale preferences (first entry is primary).
    pub locales: Vec<Locale>,
    /// Explicit direction override; `None` derives from [`Self::primary_locale`].
    pub direction: Option<LayoutDirection>,
    /// Shared catalog handle watched by this host.
    pub catalog: SharedCatalog,
    /// Logical display density multiplier for resource selection/previews.
    pub density: f32,
    /// Bumped whenever `locales`, `direction`, `density`, or `catalog` handle changes.
    pub revision: u64,
}

impl Default for ResourceEnv {
    fn default() -> Self {
        Self::new(Locale::new("en", Some("US")))
    }
}

impl ResourceEnv {
    /// Creates a resource environment defaulting to `locale` with an empty catalog.
    #[must_use]
    pub fn new(locale: Locale) -> Self {
        Self {
            catalog: SharedCatalog::empty(locale.clone()),
            locales: vec![locale],
            direction: None,
            density: 1.0,
            revision: 0,
        }
    }

    /// Attaches a shared [`SharedCatalog`] to this environment.
    #[must_use]
    pub fn with_catalog(mut self, catalog: SharedCatalog) -> Self {
        self.catalog = catalog;
        self.revision = self.revision.wrapping_add(1);
        self
    }

    /// Replaces the ordered locale preference chain.
    #[must_use]
    pub fn with_locales(mut self, locales: Vec<Locale>) -> Self {
        self.set_locales(locales);
        self
    }

    /// Sets an explicit [`LayoutDirection`] override (`None` follows primary locale).
    #[must_use]
    pub fn with_direction(mut self, direction: Option<LayoutDirection>) -> Self {
        self.set_direction(direction);
        self
    }

    /// Returns the primary locale (or `en-US` if `locales` is empty).
    #[must_use]
    pub fn primary_locale(&self) -> Locale {
        self.locales
            .first()
            .cloned()
            .unwrap_or_else(|| Locale::new("en", Some("US")))
    }

    /// Returns the effective [`LayoutDirection`] for layout and text defaults.
    #[must_use]
    pub fn effective_direction(&self) -> LayoutDirection {
        self.direction
            .unwrap_or_else(|| self.primary_locale().layout_direction())
    }

    /// Returns `true` when the effective direction is right-to-left.
    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.effective_direction().is_rtl()
    }

    /// Combined invalidation token checked before reconciliation/rendering.
    #[must_use]
    pub fn cache_key(&self) -> (u64, u64) {
        (self.revision, self.catalog.revision())
    }

    /// Sets a single primary locale and bumps `revision` if it changed.
    pub fn set_locale(&mut self, locale: Locale) -> bool {
        self.set_locales(vec![locale])
    }

    /// Replaces the ordered locale preference chain and bumps `revision` if it changed.
    pub fn set_locales(&mut self, locales: Vec<Locale>) -> bool {
        if self.locales == locales {
            return false;
        }
        self.locales = locales;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Overrides the layout direction (`None` follows the primary locale's default).
    pub fn set_direction(&mut self, direction: Option<LayoutDirection>) -> bool {
        if self.direction == direction {
            return false;
        }
        self.direction = direction;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Replaces the active catalog handle and bumps `revision`.
    pub fn set_catalog(&mut self, catalog: SharedCatalog) {
        self.catalog = catalog;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Updates logical display density and bumps `revision` if it changed.
    pub fn set_density(&mut self, density: f32) -> bool {
        let clamped = if density.is_finite() && density > 0.0 {
            density
        } else {
            1.0
        };
        if (self.density - clamped).abs() <= f32::EPSILON {
            return false;
        }
        self.density = clamped;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Resolves `key` with optional owned `{placeholder}` pairs, falling back to `fallback`.
    #[must_use]
    pub fn resolve(&self, key: &str, args: Option<&[(String, String)]>, fallback: &str) -> String {
        let res_key = ResourceKey::new(key);
        let snapshot = self.catalog.snapshot();
        match args {
            Some(pairs) if !pairs.is_empty() => {
                let refs: Vec<(&str, &str)> = pairs
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.as_str()))
                    .collect();
                snapshot
                    .catalog
                    .format_in_locales(&self.locales, &res_key, &refs)
                    .unwrap_or_else(|| interpolate_fallback(fallback, &refs))
            }
            _ => snapshot
                .catalog
                .lookup_in_locales(&self.locales, &res_key)
                .unwrap_or(fallback)
                .to_owned(),
        }
    }

    /// Formats a pluralized message against the environment's primary locale.
    #[must_use]
    pub fn resolve_plural(&self, forms: &PluralForms, count: u64) -> Option<String> {
        forms.format(&self.primary_locale(), count)
    }
}

fn interpolate_fallback(template: &str, args: &[(&str, &str)]) -> String {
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

/// Resolves a single node's `resource_key` label against `env`, preserving
/// encoded control metadata (`:true`/`:false` on Switch/Checkbox and size headers on TextEditor).
#[must_use]
pub(crate) fn resolve_node_label(node: &astra_widgets::ViewNode, env: &ResourceEnv) -> String {
    let raw = node.label.as_deref().unwrap_or("");
    let Some(key) = node.modifiers.resource_key.as_deref() else {
        return raw.to_owned();
    };
    let args = node.modifiers.resource_args.as_deref();
    match node.typed_kind() {
        astra_widgets::WidgetKind::Switch => {
            let (fallback, state) = crate::measure::split_bool_suffix(raw);
            let text = env.resolve(key, args, fallback);
            match state {
                Some(on) => format!("{text}:{on}"),
                None => text,
            }
        }
        astra_widgets::WidgetKind::Checkbox => {
            let (fallback, checked, indeterminate) = crate::measure::split_checkbox_state(raw);
            let text = env.resolve(key, args, fallback);
            if indeterminate {
                format!("{text}:indeterminate")
            } else if raw.ends_with(":true") || raw.ends_with(":false") {
                format!("{text}:{checked}")
            } else {
                text
            }
        }
        astra_widgets::WidgetKind::TextEditor => {
            if let Some((dims, fallback)) = raw.split_once('|') {
                let text = env.resolve(key, args, fallback);
                format!("{dims}|{text}")
            } else {
                env.resolve(key, args, raw)
            }
        }
        astra_widgets::WidgetKind::TextArea => {
            if let Some((dims, fallback)) = raw.split_once('|') {
                let text = env.resolve(key, args, fallback);
                format!("{dims}|{text}")
            } else {
                env.resolve(key, args, raw)
            }
        }
        _ => env.resolve(key, args, raw),
    }
}

/// Resolves the accessibility semantics label for a node against `env`.
#[must_use]
pub(crate) fn resolve_semantics_label(node: &astra_widgets::ViewNode, env: &ResourceEnv) -> String {
    if node.typed_kind() == astra_widgets::WidgetKind::SplitDivider {
        return "Split divider".to_owned();
    }
    if node.typed_kind() == astra_widgets::WidgetKind::RichText {
        return node
            .label
            .as_deref()
            .and_then(crate::ui_widgets::rich_text::RichTextSpec::decode)
            .map(|s| s.text.as_str().to_owned())
            .unwrap_or_default();
    }
    let resolved = resolve_node_label(node, env);
    #[cfg(feature = "math")]
    if let Some(formula) = crate::math::Formula::for_node(node, &resolved) {
        if !formula.spoken().is_empty() {
            return formula.spoken().to_owned();
        }
    }
    match node.typed_kind() {
        astra_widgets::WidgetKind::Switch => {
            crate::measure::split_bool_suffix(&resolved).0.to_owned()
        }
        astra_widgets::WidgetKind::Checkbox => {
            crate::measure::split_checkbox_state(&resolved).0.to_owned()
        }
        astra_widgets::WidgetKind::TextEditor => crate::rich_widgets::decode_editor_spec(&resolved)
            .2
            .to_owned(),
        astra_widgets::WidgetKind::TextArea => crate::text_area::decode_textarea_spec(&resolved)
            .4
            .to_owned(),
        _ => resolved,
    }
}

/// Creates a localized [`Text`] view resolved against the host's [`ResourceEnv`].
/// `fallback` is shown when no matching catalog entry exists.
#[must_use]
pub fn tr(key: impl Into<ResourceKey>, fallback: impl Into<String>) -> impl astra_widgets::View {
    Text::new(fallback).resource_key(key.into().0)
}

/// Creates a localized [`Text`] view with `{placeholder}` arguments.
#[must_use]
pub fn tr_args(
    key: impl Into<ResourceKey>,
    fallback: impl Into<String>,
    args: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
) -> impl astra_widgets::View {
    Text::new(fallback)
        .resource_key(key.into().0)
        .resource_args(args)
}
