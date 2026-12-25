//! Retained host for repeated declarative mounts.

use crate::AstraApp;
use astra_devtools::FrameProfile;
use astra_render::DisplayList;
use astra_style_layout::{Constraints, StyleSheet, ThemeTokens};
use astra_widgets::View;
use std::ops::{Deref, DerefMut};

#[cfg(feature = "hot-reload")]
pub use astra_devtools::RenderScope;
/// No-op render scope when development instrumentation is disabled.
#[cfg(not(feature = "hot-reload"))]
#[must_use = "keep this guard alive while constructing and rendering the view"]
pub struct RenderScope;

/// Retains one [`AstraApp`] across repeated declarative renders.
///
/// Use this instead of constructing a fresh `AstraApp` for each panel or frame.
/// Fonts, text shaping, named fields, scroll state, and retained UI nodes stay warm.
pub struct DeclarativeHost {
    app: AstraApp,
    theme: ThemeTokens,
    /// Literal overrides for `#[component(live = pane.host.live)]`.
    #[cfg(feature = "hot-reload")]
    pub live: astra_devtools::LiveValues,
    #[cfg(feature = "hot-reload")]
    edits: Option<astra_devtools::LiveFile<astra_devtools::LiveValues>>,
    #[cfg(feature = "hot-reload")]
    surface: astra_devtools::ReloadSurface,
}

impl DeclarativeHost {
    #[must_use]
    pub fn new(theme: ThemeTokens, stylesheet: StyleSheet) -> Self {
        Self::with_text_engine(theme, stylesheet, astra_text::TextEngine::new())
    }

    #[must_use]
    pub fn with_text_engine(
        theme: ThemeTokens,
        stylesheet: StyleSheet,
        text_engine: astra_text::TextEngine,
    ) -> Self {
        Self {
            app: AstraApp::with_text_engine(theme.clone(), stylesheet, text_engine),
            theme,
            #[cfg(feature = "hot-reload")]
            live: Default::default(),
            #[cfg(feature = "hot-reload")]
            edits: None,
            #[cfg(feature = "hot-reload")]
            surface: Default::default(),
        }
    }

    pub fn mount(&mut self, view: impl View, constraints: Constraints) -> FrameProfile {
        self.app.mount_and_render(view, constraints)
    }

    pub fn reconcile(&mut self, view: impl View, constraints: Constraints) -> FrameProfile {
        self.app.reconcile_and_render(view, constraints)
    }

    /// Build and reconcile a view, recording component dependencies automatically.
    /// Prefer this when invoking `#[component]` builders: the closure starts before
    /// any component reads, unlike passing an already-built view to `reconcile`.
    pub fn render<V: View>(
        &mut self,
        constraints: Constraints,
        build: impl FnOnce() -> V,
    ) -> FrameProfile {
        let _scope = self.render_scope();
        self.reconcile(build(), constraints)
    }

    /// Start before calling component builders and keep the owned guard alive
    /// through reconciliation. Records this host's reload dependencies in dev
    /// builds; ordinary builds use a zero-sized no-op guard.
    pub fn render_scope(&self) -> RenderScope {
        #[cfg(feature = "hot-reload")]
        {
            self.surface.begin_render()
        }
        #[cfg(not(feature = "hot-reload"))]
        {
            RenderScope
        }
    }

    pub fn refresh(&mut self, constraints: Constraints) -> Option<FrameProfile> {
        self.app.refresh(constraints)
    }

    pub fn set_theme(&mut self, theme: ThemeTokens) {
        if theme == self.theme {
            return;
        }
        self.app.set_theme(theme.clone());
        self.theme = theme;
    }

    pub fn app(&self) -> &AstraApp {
        &self.app
    }

    pub fn app_mut(&mut self) -> &mut AstraApp {
        &mut self.app
    }

    #[must_use]
    pub fn display_list(&self) -> &DisplayList {
        self.app.display_list()
    }
}

#[cfg(feature = "hot-reload")]
impl DeclarativeHost {
    /// Whether this report changed a component used by this host's latest render scope.
    #[must_use]
    pub fn reload_affected(&self, report: &astra_devtools::ReloadReport) -> bool {
        report.affects(self.surface.id())
    }

    /// Watch one component module per host. Prefer [`crate::watch_view!`] so
    /// the compiled snapshot and watched path always refer to the same file.
    pub fn watch_source(
        &mut self,
        path: impl Into<std::path::PathBuf>,
        compiled: &str,
        wake: impl Fn() + Send + 'static,
    ) -> Result<(), String> {
        let watcher = astra_devtools::LiveValues::watch(path, compiled, wake)?;
        self.edits = Some(watcher);
        self.live = Default::default();
        Ok(())
    }

    /// Call on the UI thread after a wake. Rebuild the view only on `Ok(true)`.
    /// A rejected save leaves the last working view and all host state intact.
    pub fn apply_reload(&mut self) -> Result<bool, String> {
        let Some(edit) = self.edits.as_mut().and_then(|file| file.take()) else {
            return Ok(false);
        };
        let next = edit?;
        if next == self.live {
            return Ok(false);
        }
        self.live = next;
        Ok(true)
    }
}

/// Watch a Rust module relative to the caller's Cargo manifest directory.
/// The callback should enqueue an event for [`DeclarativeHost::apply_reload`].
#[cfg(feature = "hot-reload")]
#[macro_export]
macro_rules! watch_view {
    ($host:expr, $path:literal, $wake:expr $(,)?) => {
        $host.watch_source(
            concat!(env!("CARGO_MANIFEST_DIR"), "/", $path),
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $path)),
            $wake,
        )
    };
}

impl Default for DeclarativeHost {
    fn default() -> Self {
        Self::new(ThemeTokens::dark(), StyleSheet::default())
    }
}

impl Deref for DeclarativeHost {
    type Target = AstraApp;

    fn deref(&self) -> &Self::Target {
        &self.app
    }
}

impl DerefMut for DeclarativeHost {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.app
    }
}
