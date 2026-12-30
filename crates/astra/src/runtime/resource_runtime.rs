//! Per-host `ResourceEnv` synchronization, direction updates, and live catalog polling.

use crate::measure::measure_layout_content;
use crate::reconcile::build_semantics;
use crate::resources::{ResourceEnv, SharedCatalog};
use crate::AstraApp;
use astra_platform::{LayoutDirection, Locale};

impl AstraApp {
    /// Replaces this host's entire [`ResourceEnv`] (locale chain, direction, density, catalog).
    pub fn set_resource_env(&mut self, env: ResourceEnv) {
        self.resource_env = env;
    }

    /// Sets the primary locale for this host. Returns `true` when it changed.
    pub fn set_locale(&mut self, locale: Locale) -> bool {
        self.resource_env.set_locale(locale)
    }

    /// Replaces the ordered locale fallback chain for this host. Returns `true` when it changed.
    pub fn set_locales(&mut self, locales: Vec<Locale>) -> bool {
        self.resource_env.set_locales(locales)
    }

    /// Overrides the host layout direction (`None` derives from the primary locale).
    pub fn set_layout_direction(&mut self, direction: Option<LayoutDirection>) -> bool {
        self.resource_env.set_direction(direction)
    }

    /// Attaches a shared [`SharedCatalog`] to this host.
    pub fn set_catalog(&mut self, catalog: SharedCatalog) {
        self.resource_env.set_catalog(catalog);
    }

    /// Returns `true` when this host's effective root direction is right-to-left.
    #[must_use]
    pub fn is_rtl(&self) -> bool {
        self.resource_env.is_rtl()
    }

    /// Watches a flat JSON locale file and applies valid saves into this host's shared catalog.
    #[cfg(feature = "hot-reload")]
    pub fn watch_json_locale(
        &mut self,
        locale: Locale,
        path: impl Into<std::path::PathBuf>,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<()> {
        let watcher = self
            .resource_env
            .catalog
            .watch_json_locale(locale, path, wake)?;
        self.catalog_watchers.push(watcher);
        Ok(())
    }

    /// Polls all attached JSON catalog watchers. Returns `true` if any catalog revision changed.
    #[cfg(feature = "hot-reload")]
    pub fn poll_catalog_watchers(&mut self) -> bool {
        let mut changed = false;
        for watcher in &mut self.catalog_watchers {
            if watcher.poll() {
                changed = true;
            }
        }
        changed
    }

    /// Returns the latest diagnostic error from each catalog watcher currently holding an error.
    #[cfg(feature = "hot-reload")]
    #[must_use]
    pub fn catalog_watch_errors(&self) -> Vec<(&std::path::Path, &str)> {
        self.catalog_watchers
            .iter()
            .filter_map(|watcher| Some((watcher.path(), watcher.last_error()?)))
            .collect()
    }

    /// Synchronizes retained layout direction and localized node labels when `resource_env`
    /// or its `SharedCatalog` revision changed. Does zero work on unchanged frames.
    pub(crate) fn sync_resource_env(&mut self) {
        let key = self.resource_env.cache_key();
        let root_rtl = self.resource_env.is_rtl();
        if key == self.last_resource_key && root_rtl == self.last_root_rtl {
            return;
        }
        let rtl_changed = root_rtl != self.last_root_rtl;
        self.last_resource_key = key;
        self.last_root_rtl = root_rtl;

        if rtl_changed {
            self.layout.set_rtl(root_rtl);
            for &id in self.nodes.keys() {
                self.render.mark_paint_dirty(id);
            }
        }

        let localized_ids: Vec<u64> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.modifiers.resource_key.is_some())
            .map(|(&id, _)| id)
            .collect();

        for id in localized_ids {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let previous = self.semantics.get(id);
            let next = build_semantics(node, &self.resource_env, previous);
            // A fixed accessible name can hide a change to the displayed translation.
            if !rtl_changed
                && node.modifiers.a11y_label.is_none()
                && previous.is_some_and(|n| n.label == next.label)
            {
                continue;
            }
            let is_rtl = self.layout.effective_rtl(id);
            let (iw, ih) =
                measure_layout_content(node, &mut self.text_engine, &self.resource_env, is_rtl);
            self.layout.set_intrinsic_size(id, iw, ih);
            self.semantics.upsert(next);
            self.render.mark_paint_dirty(id);
        }
    }
}
