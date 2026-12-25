//! Environment preview matrices on the shared headless scene.
//!
//! Render one `View`-producing closure across a typed matrix of environments
//! (theme, locale chain, viewport size, optional density) on the headless
//! [`TestScene`](super::TestScene) and get back a per-cell [`SceneSnapshot`]. The
//! same harness serves developer previews and cross-cell regression assertions.
//!
//! Each cell renders on a FRESH [`DeclarativeHost`], so a cell is a pure function
//! of `(view, env)` with no cross-cell leakage. The "same environment does zero
//! work on repeat" invariant is a separate concern, proven on a single host (see
//! the `preview_matrix` integration tests), not baked into [`PreviewMatrix::render`].
//!
//! ```
//! use astra::prelude::*;
//! use astra::testing::{PreviewEnv, PreviewMatrix, ThemeVariant};
//!
//! let matrix = PreviewMatrix::new([PreviewEnv::dark(), PreviewEnv::light()]);
//! let cells = matrix.render(|| txt!("Hello").size(120., 24.));
//! assert_eq!(cells.len(), 2);
//! assert_eq!(cells[0].env.label(), "dark/en-US/320x240");
//! ```
use super::{SceneSnapshot, TestScene};
use crate::host::DeclarativeHost;
use crate::prelude::{Constraints, View};
use crate::resources::SharedCatalog;
use astra_platform::{LayoutDirection, Locale};
use astra_render::{DrawCommand, Rect};
use astra_style_layout::{StyleSheet, ThemeTokens};

/// Which built-in theme a preview cell renders under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeVariant {
    Dark,
    Light,
}

impl ThemeVariant {
    /// Maps to the concrete [`ThemeTokens`] the host applies.
    #[must_use]
    pub fn tokens(self) -> ThemeTokens {
        match self {
            Self::Dark => ThemeTokens::dark(),
            Self::Light => ThemeTokens::light(),
        }
    }

    /// Short label used in `PreviewEnv::label` and failure messages.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// One cell of a preview/regression matrix: a fully specified render environment.
#[derive(Debug, Clone)]
pub struct PreviewEnv {
    pub theme: ThemeVariant,
    /// Ordered locale chain; the first entry is primary and drives direction.
    pub locales: Vec<Locale>,
    /// Explicit direction override; `None` derives from the primary locale.
    pub direction: Option<LayoutDirection>,
    pub width: f32,
    pub height: f32,
    pub density: f32,
    /// Optional catalog so localized views resolve real strings per cell.
    pub catalog: Option<SharedCatalog>,
}

impl PreviewEnv {
    fn with_theme(theme: ThemeVariant) -> Self {
        Self {
            theme,
            locales: vec![Locale::new("en", Some("US"))],
            direction: None,
            width: 320.0,
            height: 240.0,
            density: 1.0,
            catalog: None,
        }
    }

    /// Start a dark-theme cell with defaults (`en-US`, `320x240`, density `1.0`).
    #[must_use]
    pub fn dark() -> Self {
        Self::with_theme(ThemeVariant::Dark)
    }

    /// Start a light-theme cell with defaults (`en-US`, `320x240`, density `1.0`).
    #[must_use]
    pub fn light() -> Self {
        Self::with_theme(ThemeVariant::Light)
    }

    /// Set a single primary locale from a BCP-47 tag.
    ///
    /// # Panics
    /// Panics with an actionable message if `tag` is not a parseable BCP-47 tag.
    /// This is a test-only convenience; a bad tag is a test bug. Use
    /// [`PreviewEnv::try_locale`] when asserting on malformed input.
    #[must_use]
    pub fn locale(self, tag: &str) -> Self {
        self.try_locale(tag).unwrap_or_else(|err| panic!("{err}"))
    }

    /// Fallible variant of [`PreviewEnv::locale`] for callers testing bad tags.
    ///
    /// # Errors
    /// Returns a message naming the unparseable `tag`.
    pub fn try_locale(mut self, tag: &str) -> Result<Self, String> {
        let locale = Locale::parse(tag).ok_or_else(|| {
            format!("PreviewEnv::locale: `{tag}` is not a valid BCP-47 locale tag")
        })?;
        self.locales = vec![locale];
        Ok(self)
    }

    /// Set the primary (and only) locale from an already-parsed [`Locale`].
    #[must_use]
    pub fn with_locale(mut self, locale: Locale) -> Self {
        self.locales = vec![locale];
        self
    }

    /// Set an ordered fallback chain from BCP-47 tags.
    ///
    /// # Panics
    /// Panics with an actionable message on the first unparseable tag.
    #[must_use]
    pub fn locales<const N: usize>(mut self, tags: [&str; N]) -> Self {
        self.locales = tags
            .iter()
            .map(|tag| {
                Locale::parse(tag).unwrap_or_else(|| {
                    panic!("PreviewEnv::locales: `{tag}` is not a valid BCP-47 locale tag")
                })
            })
            .collect();
        self
    }

    /// Set an ordered fallback chain from already-parsed locales.
    #[must_use]
    pub fn locale_chain(mut self, locales: Vec<Locale>) -> Self {
        self.locales = locales;
        self
    }

    /// Force right-to-left direction, overriding the locale's own direction.
    #[must_use]
    pub fn rtl(mut self) -> Self {
        self.direction = Some(LayoutDirection::Rtl);
        self
    }

    /// Force left-to-right direction, overriding the locale's own direction.
    #[must_use]
    pub fn ltr(mut self) -> Self {
        self.direction = Some(LayoutDirection::Ltr);
        self
    }

    /// Set the viewport width and height.
    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Set the resource density (default `1.0`). No layout-scaling consumer yet.
    #[must_use]
    pub fn density(mut self, density: f32) -> Self {
        self.density = density;
        self
    }

    /// Attach a shared catalog so localized views resolve real strings.
    #[must_use]
    pub fn catalog(mut self, catalog: SharedCatalog) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// Stable, human-readable identity `"{theme}/{primary-locale}/{w}x{h}"`.
    ///
    /// Used in cross-cell assertion failure messages and as a map key.
    #[must_use]
    pub fn label(&self) -> String {
        let locale = self
            .locales
            .first()
            .map_or_else(|| "und".to_string(), Locale::to_string);
        format!(
            "{}/{}/{}x{}",
            self.theme.label(),
            locale,
            self.width as i64,
            self.height as i64,
        )
    }

    /// Build a fresh [`TestScene`] with this environment applied to its host.
    fn build_scene(&self) -> TestScene {
        let host = DeclarativeHost::new(self.theme.tokens(), StyleSheet::default());
        let mut scene = TestScene {
            host,
            constraints: Constraints {
                max_width: self.width,
                max_height: self.height,
            },
            screenshot_handler: None,
        };
        if let Some(catalog) = &self.catalog {
            scene.host.set_catalog(catalog.clone());
        }
        scene.host.set_locales(self.locales.clone());
        // Only override when explicit; `None` lets the locale drive direction.
        if self.direction.is_some() {
            scene.host.set_layout_direction(self.direction);
        }
        scene.host.resource_env.set_density(self.density);
        scene
    }
}

/// One rendered matrix cell: its environment and the frame it produced.
#[derive(Debug, Clone)]
pub struct PreviewCell {
    pub env: PreviewEnv,
    pub snapshot: SceneSnapshot,
}

/// Builds and renders one view across an ordered list of [`PreviewEnv`] cells.
///
/// Order is deterministic: [`PreviewMatrix::render`] returns cells in `envs`
/// order, and [`PreviewMatrix::cartesian`] expands row-major (themes, then
/// locales, then sizes).
#[derive(Debug, Clone)]
pub struct PreviewMatrix {
    envs: Vec<PreviewEnv>,
}

impl PreviewMatrix {
    /// Start from an explicit ordered list of cells.
    #[must_use]
    pub fn new(envs: impl IntoIterator<Item = PreviewEnv>) -> Self {
        Self {
            envs: envs.into_iter().collect(),
        }
    }

    /// Cartesian product `themes x locales x sizes`, row-major in that order.
    ///
    /// The outer loop is `themes`, then `locales`, then `sizes`; `density` stays
    /// at the default and `catalog` is unset until [`PreviewMatrix::with_catalog`].
    #[must_use]
    pub fn cartesian(themes: &[ThemeVariant], locales: &[Locale], sizes: &[(f32, f32)]) -> Self {
        let mut envs = Vec::with_capacity(themes.len() * locales.len() * sizes.len());
        for &theme in themes {
            for locale in locales {
                for &(width, height) in sizes {
                    envs.push(
                        PreviewEnv::with_theme(theme)
                            .with_locale(locale.clone())
                            .size(width, height),
                    );
                }
            }
        }
        Self { envs }
    }

    /// Attach one shared catalog to every cell (chainable).
    #[must_use]
    pub fn with_catalog(mut self, catalog: SharedCatalog) -> Self {
        for env in &mut self.envs {
            env.catalog = Some(catalog.clone());
        }
        self
    }

    /// Render `build` once per cell on a FRESH host and return one snapshot per
    /// cell, in order. `build` is called once per cell.
    #[must_use]
    pub fn render<V: View>(&self, build: impl Fn() -> V) -> Vec<PreviewCell> {
        self.envs
            .iter()
            .map(|env| {
                let mut scene = env.build_scene();
                let snapshot = scene.render(build());
                PreviewCell {
                    env: env.clone(),
                    snapshot,
                }
            })
            .collect()
    }
}

/// Assertions that must hold across every cell of a matrix.
///
/// Failure messages name the first offending cell's [`PreviewEnv::label`] so a red
/// test points at the exact environment.
pub trait PreviewCellsExt {
    /// Every cell has a semantic node with exactly this `label`.
    ///
    /// # Panics
    /// Panics naming the first cell that lacks the label.
    fn assert_label_in_every_cell(&self, label: &str);

    /// `check` holds for every cell.
    ///
    /// # Panics
    /// Panics naming `what` and the first cell for which `check` returns `false`.
    fn assert_every(&self, what: &str, check: impl Fn(&PreviewCell) -> bool);

    /// No text run in any cell overflows its node rect (the "no text clips" probe).
    ///
    /// Scoped to [`DrawCommand::AlignedTextRun`], the only text command carrying a
    /// rect; plain `TextRun`/`StyledTextRun` only carry an origin and are skipped.
    /// A run clips when its rect extends past the cell viewport on any edge.
    ///
    /// # Panics
    /// Panics naming the first clipping run's text and its cell label.
    fn assert_no_text_clipped(&self);
}

impl PreviewCellsExt for [PreviewCell] {
    fn assert_label_in_every_cell(&self, label: &str) {
        for cell in self {
            assert!(
                cell.snapshot.get_by_label(label).is_some(),
                "cell `{}` is missing a semantic node labeled `{label}`",
                cell.env.label(),
            );
        }
    }

    fn assert_every(&self, what: &str, check: impl Fn(&PreviewCell) -> bool) {
        for cell in self {
            assert!(
                check(cell),
                "cell `{}` failed check: {what}",
                cell.env.label(),
            );
        }
    }

    fn assert_no_text_clipped(&self) {
        const EPS: f32 = 1e-3;
        for cell in self {
            let viewport = Rect::new(0.0, 0.0, cell.env.width, cell.env.height);
            for cmd in &cell.snapshot.display_list.commands {
                let DrawCommand::AlignedTextRun { rect, text, .. } = cmd else {
                    continue;
                };
                let clipped = rect.x < viewport.x - EPS
                    || rect.y < viewport.y - EPS
                    || rect.x + rect.width > viewport.x + viewport.width + EPS
                    || rect.y + rect.height > viewport.y + viewport.height + EPS;
                assert!(
                    !clipped,
                    "cell `{}` clips text `{text}`: run {rect:?} exceeds viewport {viewport:?}",
                    cell.env.label(),
                );
            }
        }
    }
}
