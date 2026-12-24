# P3: Environment Preview Matrices on the Shared Scene

Status: planning only. No code in this document ships. It is the build sheet for a
coder to implement feature P3 on top of the green `main` (P0/P1/P2 merged).

## 1. Goal

Let a developer render one `View`-producing closure across a typed matrix of
environments (theme, locale chain, viewport size, optional density) on the headless
`TestScene`, and get back a per-cell `SceneSnapshot` that serves both design preview
and regression assertions. This is the "one harness for developer previews and
regression tests" lesson from `docs/FRAMEWORK_LESSONS.md` (section "One harness for
developer previews and regression tests", lines 178+), adopting Compose/Flutter's
viewport + locale + theme + density preview parameters as a small, typed matrix.

This is additive test infrastructure. Nothing here is irreversible.

## 2. Grounding: what already exists (verified)

All paths relative to repo root unless noted.

- `crates/astra/src/testing.rs` (395 lines): `TestScene { host: DeclarativeHost, constraints }`.
  - `new(constraints)`, `render(view)`, `render_with(build)`, `resize(constraints)`,
    `dispatch`, `settle`, `advance`, `advance_until_idle`, `advance_until`.
  - `capture(profile) -> SceneSnapshot` builds the snapshot from `self.host`.
  - `SceneSnapshot` fields: `constraints`, `display_list`, `hit_targets`, `semantics`,
    `focused`, `profile`, `reconcile`. Helpers: `get_by_label`, `get_all_by_role`,
    `get_by_role_and_label`.
  - The file is 395 lines against the 500-line cap. A full matrix API plus its
    doctests would push it over. **The matrix API must live in a new sibling module**
    (see section 8).
- `crates/astra/src/runtime/host.rs` (`DeclarativeHost`, 169 lines):
  - `set_theme(ThemeTokens)` is defined here and is **guarded**: `if theme == self.theme { return; }`,
    so re-applying the same theme is a no-op before it reaches `AstraApp::set_theme`.
  - `DeclarativeHost` derefs to `AstraApp` (`Deref`/`DerefMut`), so all `AstraApp`
    methods are callable on `scene.host`.
  - `Default` = `ThemeTokens::dark()` + `StyleSheet::default()`.
- `crates/astra/src/lib.rs` (`AstraApp`):
  - `set_theme(theme)` marks every retained node style- and paint-dirty (full
    invalidation). Note: this is the *unguarded* inner method; the guarded one on
    `DeclarativeHost` is what the matrix should call.
  - `render_frame` calls `self.sync_resource_env()` first, then style/layout/paint.
  - `pub resource_env: ResourceEnv` is a public field.
  - `refresh(constraints) -> Option<FrameProfile>` returns `None` before first mount.
  - `reset(theme, stylesheet)` discards the mounted view and transient UI state while
    keeping fonts/shaping warm (relevant to the per-cell isolation decision).
- `crates/astra/src/runtime/resource_runtime.rs` (`impl AstraApp`):
  - `set_locale(Locale) -> bool`, `set_locales(Vec<Locale>) -> bool`,
    `set_layout_direction(Option<LayoutDirection>) -> bool`, `set_catalog(SharedCatalog)`,
    `is_rtl() -> bool`, `set_resource_env(ResourceEnv)`.
  - `sync_resource_env()` does **zero work** when `resource_env.cache_key()` and the
    root RTL flag are unchanged; otherwise it flips `layout.set_rtl`, re-measures
    localized nodes, and marks them paint-dirty. This is the zero-work hinge for
    repeated identical environments.
- `crates/astra/src/runtime/resources.rs` (`ResourceEnv`):
  - Fields `locales: Vec<Locale>`, `direction: Option<LayoutDirection>`,
    `catalog: SharedCatalog`, `density: f32`, `revision: u64`.
  - `set_locale`/`set_locales`/`set_direction`/`set_density` each bump `revision`
    only on an actual change; `cache_key() = (revision, catalog.revision())`.
  - `is_rtl()` derives from `effective_direction()` (explicit override or primary
    locale's `layout_direction()`).
- `submodules/astra-style-layout/src/style_sys/tokens.rs`:
  - `ThemeTokens::dark()` / `ThemeTokens::light()` (both `const fn`); `pub mode: ThemeMode`.
  - **No `ThemeVariant` type exists yet.** We introduce one in the testing layer only
    (see section 4), mapping to `ThemeTokens::dark()/light()`. We do not touch tokens.rs.
- `astra_platform::Locale` (`submodules/astra-platform/src/i18n_sys/i18n.rs`):
  - `Locale::parse(tag: &str) -> Option<Self>` (note: `Option`, must be unwrapped or
    handled), `Locale::new(lang, Some(region))`, `Locale::layout_direction()`.
  - `LayoutDirection::is_rtl(self) -> bool`.
- Existing reference test: `crates/astra/tests/resource_env_rtl.rs`. It already
  demonstrates the exact mechanics the matrix reuses:
  - `scene.host.set_catalog(catalog)`, `scene.host.set_locale(Locale::parse("ar-SA").unwrap())`.
  - RTL assertion via `scene.host.is_rtl()` and via `AlignedTextRun { align }` draw
    commands in the display list (`TextAlign::End` for Arabic start-aligned text).
  - Zero-work assertion pattern: `idle.profile.layouts_recomputed == 0 && idle.profile.nodes_repainted == 0`.
  - Direction mirroring geometry: logical padding `start=20,end=6` swaps to `left=6,right=20`
    in RTL; a `.ltr()` subtree stays LTR inside an RTL host.
- Doctest wiring: `crates/astra-app/src/lib.rs` (~line 378) attaches `README.md`,
  `docs/GETTING_STARTED.md`, `docs/COOKBOOK.md` via `#[doc = include_str!(...)]` in
  `mod _guide_doctests`. The new COOKBOOK recipe compiles through this path.

## 3. Design decisions (all defaults chosen; maintainer is away)

### 3.1 Per-cell isolation strategy — DECIDED: fresh host per cell

Two options:

- **(A) Mutate one `TestScene` sequentially** (apply env -> render -> snapshot ->
  next env). Pro: exercises the retained incremental path and the zero-work
  invariant directly. Con: cell N observes retained state from cell N-1 (text edit
  buffers, scroll offsets, focus, animation), so a "preview" is not a clean render of
  the view in that environment; cross-cell comparisons are contaminated by order.
- **(B) Fresh `DeclarativeHost` per cell.** Pro: each cell is a clean, order-independent
  render of the view in that environment — correct semantics for a *preview matrix*
  and for regression comparison across cells. Con: does not itself test retained
  incremental reuse.

**Decision: (B), a fresh host per cell**, because a preview matrix must be a pure
function of (view, env) with no cross-cell leakage, and cross-cell assertions
(section 6) must compare like with like. The zero-work invariant (a *different*
concern — "same env twice does nothing") is still proven, but on a dedicated
single-host path inside each cell: within one cell we apply the environment, render,
then render the identical view+env again and assert the second frame did zero
layout/paint work. This keeps both properties without conflating them.

Fonts/shaping are per-host (`TextEngine::new()` in `AstraApp::new`), so a fresh host
reloads heuristic metrics cheaply; acceptable for headless tests. If per-cell host
construction ever proves too slow, a future optimization is a single host with
`reset(theme, stylesheet)` between cells, but that is out of scope for P3.

### 3.2 Matrix shape — DECIDED: explicit list, with a cartesian builder

The public builder accepts explicit environment cells **and** offers a cartesian
helper (`themes x locales x sizes`) that expands to an explicit ordered list. Explicit
order makes determinism trivial to state and test (section 7). Cartesian expansion
order is fixed and documented: outer loop themes, then locales, then sizes (row-major),
matching the order the fields are declared on the builder.

### 3.3 Density — DECIDED: include the field, defer ergonomic surface

`ResourceEnv` already carries `density: f32` and `set_density`. Include `density` in
`PreviewEnv` (default `1.0`) and apply it via `host.resource_env.set_density(..)` so
the typed descriptor is complete and future-proof, but keep only a single `.density(f32)`
setter. We do not add density-specific assertions in P3 (no public API consumes
density for layout scaling yet beyond resource selection); document this as a known
gap (section 11).

### 3.4 Return type — DECIDED: `Vec<PreviewCell>` where `PreviewCell { env, snapshot }`

A `Vec` of a named struct (not a bare tuple, not a map) keeps order explicit, lets
cross-cell helpers iterate cleanly, and gives each cell a stable, self-describing
identity. A `label()` on `PreviewEnv` (e.g. `"dark/ar-SA/360x120"`) powers readable
assertion failure messages and doubles as a map key if a caller wants one.

### 3.5 Scene end-state — DECIDED: matrix consumes a builder, leaves no shared scene

Because each cell owns its host, the matrix run does not mutate any caller-held
`TestScene`. The entry point is a standalone `PreviewMatrix` builder with a
`render(build)` method, not a `&mut self` method on `TestScene`. This sidesteps the
"leave the scene in a defined state" requirement entirely: there is no shared scene to
leave dirty. (A thin convenience `TestScene::preview_matrix()` constructor that just
forwards size defaults is optional; see FEAT-B steps.)

## 4. The typed environment descriptor

New module `crates/astra/src/testing/preview.rs` (see section 8 for the module split).

```rust
/// Which built-in theme a preview cell renders under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeVariant { Dark, Light }

impl ThemeVariant {
    /// Maps to the concrete `ThemeTokens` the host applies.
    pub fn tokens(self) -> ThemeTokens { /* Dark => dark(), Light => light() */ }
}

/// One cell of a preview/regression matrix: a fully specified render environment.
#[derive(Debug, Clone)]
pub struct PreviewEnv {
    pub theme: ThemeVariant,
    /// Ordered locale chain; first entry is primary and drives direction.
    pub locales: Vec<Locale>,
    /// Explicit direction override; `None` derives from the primary locale.
    pub direction: Option<LayoutDirection>,
    pub width: f32,
    pub height: f32,
    pub density: f32,
    /// Optional catalog so localized views resolve real strings per cell.
    pub catalog: Option<SharedCatalog>,
}
```

Ergonomic constructors / builders (all `#[must_use]`, chainable):

- `PreviewEnv::dark()` / `PreviewEnv::light()` — start from a theme with sensible
  defaults (`en-US`, `320x240`, density `1.0`, no explicit direction, no catalog).
- `.locale(&str)` — set a single primary locale from a BCP-47 tag; panics with an
  actionable message on an unparseable tag (test-only helper, misuse is a test bug,
  per AGENTS.md "actionable panic message"). Provide `.try_locale(&str) -> Result<Self, String>`
  for callers that want to assert on bad tags without a panic.
- `.locales([&str; N])` / `.locale_chain(Vec<Locale>)` — fallback chains.
- `.rtl()` / `.ltr()` — force `direction = Some(Rtl|Ltr)` (mirrors the existing
  `.ltr()` subtree idiom and `set_layout_direction`).
- `.size(w, h)` — viewport.
- `.density(f32)`.
- `.catalog(SharedCatalog)` — attach strings.
- `label() -> String` — `"{theme}/{primary-locale}/{w}x{h}"`, used in failure messages.

Applying a `PreviewEnv` to a fresh `DeclarativeHost` (internal helper):

1. Build host with `DeclarativeHost::new(env.theme.tokens(), StyleSheet::default())`.
2. If `env.catalog` is `Some`, `host.set_catalog(catalog)`.
3. `host.set_locales(env.locales)` (or `set_locale` for the single case).
4. `host.set_layout_direction(env.direction)` (only when `Some`; leaving it `None`
   lets the locale drive direction, matching `ResourceEnv::effective_direction`).
5. `host.resource_env.set_density(env.density)`.
6. Wrap in a `TestScene`-equivalent with `Constraints { max_width: env.width, max_height: env.height }`.

## 5. The matrix API

```rust
/// Builds and renders one view across an ordered list of `PreviewEnv` cells.
pub struct PreviewMatrix { envs: Vec<PreviewEnv> }

impl PreviewMatrix {
    /// Start from an explicit ordered list of cells.
    pub fn new(envs: impl IntoIterator<Item = PreviewEnv>) -> Self;

    /// Cartesian product: themes x locales x sizes, row-major in that order.
    /// `sizes` is `&[(f32, f32)]`. `catalog`/`density` apply to every cell.
    pub fn cartesian(
        themes: &[ThemeVariant],
        locales: &[Locale],
        sizes: &[(f32, f32)],
    ) -> Self;

    /// Attach one shared catalog to every cell (chainable).
    pub fn with_catalog(self, catalog: SharedCatalog) -> Self;

    /// Render `build` once per cell on a FRESH host, return one snapshot per cell
    /// IN ORDER. `build` is `impl Fn() -> V` (called once per cell).
    pub fn render<V: View>(&self, build: impl Fn() -> V) -> Vec<PreviewCell>;
}

/// One rendered matrix cell: its environment and the frame it produced.
#[derive(Debug, Clone)]
pub struct PreviewCell {
    pub env: PreviewEnv,
    pub snapshot: SceneSnapshot,
}
```

`render` per cell:

1. Construct a fresh host from `env` (section 4 steps).
2. First render: `scene.render(build())` -> frame A.
3. Zero-work probe (per-cell determinism guarantee): `scene.render(build())` again,
   same env, assert frame B did `layouts_recomputed == 0 && nodes_repainted == 0`.
   Store frame A as the cell snapshot (the clean first render). The probe runs inside
   `render` only in debug assertions? **Decision:** do NOT bake the probe into
   `render` (it would double every caller's render cost and couple concerns). Instead
   expose it as a dedicated test (FEAT-D) and a reusable helper
   `PreviewCell`-level is unnecessary; the zero-work test constructs its own host and
   asserts directly. `render` returns the first clean frame per cell.
4. Push `PreviewCell { env: env.clone(), snapshot: frame_a }`.

## 6. Cross-cell regression-assertion ergonomics

Minimal, composable helpers on a thin extension trait or free functions over
`&[PreviewCell]`. Keep the surface small; show the pattern, not a framework.

```rust
/// Assertions that must hold across every cell of a matrix.
pub trait PreviewCellsExt {
    /// Every cell has a semantic node with exactly this label. Panics naming the
    /// first offending cell's `env.label()` otherwise.
    fn assert_label_in_every_cell(&self, label: &str);

    /// `check` holds for every cell; on failure the message names `env.label()`.
    fn assert_every(&self, what: &str, check: impl Fn(&PreviewCell) -> bool);

    /// No `AlignedTextRun` / text run in any cell overflows its node rect
    /// (the "no text clips" probe), using display_list + hit_targets geometry.
    fn assert_no_text_clipped(&self);
}
```

- `assert_label_in_every_cell` is built on `SceneSnapshot::get_by_label`.
- `assert_no_text_clipped` iterates `display_list.commands` for text-run commands and
  checks each run rect fits within the cell's viewport (and, where resolvable, the
  owning hit-target rect). This reuses the existing `DrawCommand::AlignedTextRun { rect, .. }`
  shape already matched in `resource_env_rtl.rs`'s `aligned_texts` helper. The coder
  must confirm the exact `DrawCommand` variants for text (grep `DrawCommand::` in
  `astra-render`) and include wrapped/plain runs, not only aligned ones.
- `assert_every` is the general escape hatch (focus order, element presence, counts).

Failure messages must include `env.label()` so a red test points at the exact cell.

## 7. Determinism & zero-work requirements

- **Deterministic order:** `render` returns cells in `envs` order; `cartesian` expands
  row-major (themes, then locales, then sizes). A test asserts the returned
  `env.label()` sequence equals the expected fixed list.
- **Zero-work on repeat (same env twice):** a dedicated test builds one host, applies
  an env, renders the view, renders the identical view again, and asserts
  `layouts_recomputed == 0 && nodes_repainted == 0` — mirroring the idle-frame
  assertion already proven in `resource_env_rtl.rs`. This is the "same environment =>
  zero work" invariant. (Cross-cell isolation in section 3.1 is a *separate* property;
  the matrix uses fresh hosts and therefore each cell's first frame legitimately does
  real work.)

## 8. File-by-file change map (≤500 lines/file; folder-grouping rule)

`crates/astra/src/testing.rs` is 395 lines, close to the 500 cap. Per AGENTS.md
folder-grouping ("group into cohesive domain folders before any `src/` exceeds 8 top
-level files" and the 500-line cap), convert `testing` into a folder module:

- **Create** `crates/astra/src/testing/mod.rs`: move the current `testing.rs` content
  here unchanged (TestScene, SceneSnapshot, AutomationHandler impl), add
  `mod preview; pub use preview::{PreviewEnv, PreviewMatrix, PreviewCell, ThemeVariant, PreviewCellsExt};`.
  Keep the existing module doc comment and all existing public re-exports stable.
- **Create** `crates/astra/src/testing/preview.rs` (new, target ≤ ~300 lines): the
  descriptor (section 4), the matrix (section 5), the cross-cell helpers (section 6),
  and their unit doctests. If it approaches 500 lines, split cross-cell assertions into
  `crates/astra/src/testing/preview_assert.rs`.
- **Delete** `crates/astra/src/testing.rs` (replaced by `testing/mod.rs`). `lib.rs`
  already says `pub mod testing;` so a folder module is a drop-in; no `lib.rs` edit
  needed beyond confirming the re-export line. Verify `pub use` surface is unchanged so
  existing `use astra::testing::TestScene;` imports keep working (they must: the RTL
  test and the testing doctests depend on it).

No changes to `tokens.rs`, `host.rs`, `lib.rs` public API, or `resources.rs`.
`ThemeVariant` lives only in the testing layer. If the coder finds that moving
`testing.rs` into a folder churns more than the file content (e.g. intra-crate
`pub(crate)` visibility), prefer a flat sibling `crates/astra/src/testing_preview.rs`
with `pub mod testing_preview;` re-exported from `testing` — but the folder form is
preferred for grouping. Decide based on what keeps the diff scoped; document the choice
in the PR.

- **New test file** `crates/astra/tests/preview_matrix.rs`: the headless tests
  (section 10). Reuse the `sample_catalog()` shape from `resource_env_rtl.rs`
  (duplicate the small helper locally or factor it into `tests/support/` — prefer a
  local copy to keep the diff scoped unless a shared helper already exists in
  `tests/support/`).
- **Docs** `docs/COOKBOOK.md`: append one recipe (section 10, item 9). Already wired as
  a doctest through `crates/astra-app/src/lib.rs`, so it compiles under
  `cargo test --doc -p astra-app`.

## 9. Red -> green task breakdown

Each FEAT ends by running the full gate on Linux:
`cargo test --workspace && cargo run -p astra --example counter && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
with the pinned toolchain env and `--locked`.

- **FEAT-A — Module split (no behavior change).** Convert `testing.rs` to
  `testing/mod.rs`; add empty `preview.rs` with `mod`/`pub use` wiring. Confirm the
  entire existing public surface and all existing tests/doctests still pass. This
  isolates the mechanical move from the feature so a regression is attributable.
  Gate must be green with zero new behavior.
- **FEAT-B — Descriptor + apply.** Implement `ThemeVariant`, `PreviewEnv`, its
  constructors/builders, `label()`, and the internal "apply env to fresh host +
  TestScene" helper. Add a doctest on `PreviewEnv` showing `dark().locale("ar").size(..)`.
  Gate green.
- **FEAT-C — Matrix + return type.** Implement `PreviewMatrix::new`, `cartesian`,
  `with_catalog`, `render`, and `PreviewCell`. Add a doctest rendering a 2-cell matrix.
  Gate green.
- **FEAT-D — Cross-cell helpers + full test suite.** Implement `PreviewCellsExt`
  (`assert_label_in_every_cell`, `assert_every`, `assert_no_text_clipped`). Add
  `crates/astra/tests/preview_matrix.rs` with all section-10 tests, including the
  deliberately-clipping negative case (use `#[should_panic]`). Gate green.
- **FEAT-E — COOKBOOK recipe.** Append the 2x2 theme x locale recipe with a cross-cell
  assertion to `docs/COOKBOOK.md`; confirm `cargo test --doc -p astra-app` compiles it.
  Gate green.

FEAT-A is a prerequisite for B–E. B precedes C precedes D. E depends on B–D existing
(the recipe uses the full API). No two FEATs are independent; run them in order.

## 10. Tests (all headless, on `TestScene`/`DeclarativeHost`)

In `crates/astra/tests/preview_matrix.rs` unless noted:

1. **theme_matrix_same_layout_differing_paint:** render the same view under
   `PreviewEnv::dark()` and `.light()` at one size. Assert the two snapshots have
   **identical layout geometry** (compare each hit-target rect / node rect pairwise)
   but **differing theme-driven draw commands** (e.g. background/surface fill colors in
   `display_list` differ). Grounds on: `set_theme` changes paint, not layout, and
   `ThemeTokens` dark vs light differ only in colors + mode (verified in tokens.rs).
2. **rtl_cell_mirrors_ltr_geometry:** a 2-cell matrix with `en-US` and `ar-SA`
   (catalog from a local `sample_catalog`). Assert `ar` cell `is_rtl`-equivalent
   behavior via mirrored geometry: a start-aligned text run is `TextAlign::End` and the
   row's leading element sits at the mirrored x, exactly as `resource_env_rtl.rs`
   asserts. Confirms RTL is driven by existing i18n machinery, not reimplemented.
3. **compact_vs_wide_wrapping:** same text-heavy view at `(compact w, h)` vs
   `(wide w, h)`. Assert different line counts / wrapped-run counts in the two cells'
   display lists (compact wraps to more lines). Grounds on existing text-wrap paths.
4. **cross_cell_label_assertion_passes:** a well-formed view with a stable label (e.g.
   a localized title present in every locale of the catalog); `assert_label_in_every_cell`
   passes across a 2x2 theme x locale matrix.
5. **cross_cell_clip_assertion_fails (`#[should_panic]`):** a deliberately clipping view
   (text far wider than a tiny viewport, fixed size so it cannot wrap); `assert_no_text_clipped`
   panics, and the panic message names the offending `env.label()`.
6. **deterministic_order:** assert `cartesian(&[Dark,Light], &[en,ar], &[(320,240),(640,240)])`
   returns cells whose `env.label()` sequence equals the fixed expected row-major list.
7. **zero_work_on_repeat_same_env:** one host, apply env, render view, render identical
   view again, assert `layouts_recomputed == 0 && nodes_repainted == 0` (idle frame).

## 11. Docs: COOKBOOK recipe (doctest-compiled)

Append to `docs/COOKBOOK.md` a recipe "Preview a view across themes and locales":
a `rust` block (NOT `ignore`) that builds a `SharedCatalog` with en + ar entries,
constructs `PreviewMatrix::cartesian(&[ThemeVariant::Dark, ThemeVariant::Light],
&[Locale::parse("en-US").unwrap(), Locale::parse("ar-SA").unwrap()], &[(360.0, 120.0)])
.with_catalog(catalog)`, calls `.render(|| /* view */)`, then
`cells.assert_label_in_every_cell("...")` and asserts `cells.len() == 4`. It must
compile and pass under `cargo test --doc -p astra-app` via the existing
`#[doc = include_str!("../../../docs/COOKBOOK.md")]` wiring in
`crates/astra-app/src/lib.rs`. Use only the blessed prelude API
(`use astra::prelude::*;` + `use astra::testing::{PreviewMatrix, ThemeVariant};`).

## 12. Risks / open questions (each with a chosen default)

1. **Exact text `DrawCommand` variants for the clip probe.** `resource_env_rtl.rs`
   only matches `AlignedTextRun`. There may be other text-run variants (plain,
   wrapped). **Default:** the coder greps `DrawCommand::` in `astra-render` during
   FEAT-D and matches all text-bearing variants in `assert_no_text_clipped`; if only
   `AlignedTextRun` carries a rect, scope the helper to it and document the limit in
   the helper's doc comment. Non-blocking.
2. **Module move churn (`testing.rs` -> `testing/mod.rs`).** Risk of disturbing
   `pub(crate)` visibility or re-export paths. **Default:** FEAT-A does the move alone
   with zero behavior change and the gate green before any feature code lands; if the
   folder move proves noisy, fall back to a flat `testing_preview.rs` sibling
   (section 8). Reversible either way.
3. **Fresh-host-per-cell cost.** Each cell builds a new `TextEngine`/host. **Default:**
   accept it for headless tests; matrices are small (≤ low dozens of cells). Note
   `reset()` as a future optimization if needed. Non-blocking.
4. **Density has no layout-scaling consumer yet.** `density` reaches `ResourceEnv`
   but P3 adds no assertion that density changes geometry. **Default:** include the
   field and setter for completeness, add no density test, document the gap here. If a
   reviewer wants density excluded, it is a one-line removal (reversible).
5. **`.locale(&str)` panic vs Result.** `Locale::parse` returns `Option`. A panicking
   convenience is ergonomic in tests but violates "prefer Result on recoverable input."
   **Default:** provide both — `.locale(&str)` panics with an actionable message
   (test-only misuse) and `.try_locale(&str) -> Result<Self, String>` for the strict
   path. Matches AGENTS.md guidance (actionable panic, Result available).
6. **"Identical layout geometry" tolerance across themes.** Dark/light share font
   sizes, so geometry should be bit-identical, but float comparison is fragile.
   **Default:** compare rects with a small epsilon (e.g. `1e-3`), as `resource_env_rtl.rs`
   does for RTL coordinates.

Nothing in this plan is irreversible: it is additive test-only infrastructure plus one
mechanical module move and one appended doctest.
