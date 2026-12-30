# Framework improvements: implementation evidence

2026-12-22. Source scope: [Flutter/Compose lessons](FRAMEWORK_LESSONS.md).
Foundations and sibling-local identity are delivered, not the entire roadmap.
All changes are local; no commits or pushes were made.

## Delivered

### Retained layout correctness

`astra::reconcile::build_layout` now supplies the same layout inputs on initial
mount and retained updates. `LayoutTree::update` in `astra-style-layout` replaces
inputs while preserving topology, cached geometry and explicit boundary policy.
Updating a fixed boundary also invalidates its parent so siblings can move.
Moving a clean subtree translates its descendants without remeasuring them.

The retained source tree and hit metadata now update with a patched view, even
when its geometry is unchanged. This fixes dispatch of stale click actions and
updates clipping without forcing a layout pass.

Tests compare retained and fresh geometry, hit targets and display commands for
15 layout edits and reversals, including width, height, padding, minimum/maximum
size, fill, alignment, justification, flex parameters and aspect ratio. Separate
tests cover action edits, clipping, scroll-extent changes and paint-only edits.

### Structured hot-reload outcomes

`HotReload::apply_report()` returns changed module/component identities,
including reverted overrides. Typed failures distinguish invalid source,
rebuild-required edits and unavailable files. Valid modules can apply alongside
rejected modules. Registration failures wake the UI and appear in the report.
`apply()` remains a boolean convenience with error logging.

Application timing is exposed, but end-to-end latency and p95 are not measured.
Source line/column diagnostics and automatic surface routing are not implemented.

### Headless component scene

`astra::testing::TestScene` uses the real retained host and normalized input.
Detached snapshots expose display commands, hits, semantics, focus, constraints,
reconciliation statistics and frame counters. Resize refreshes the existing tree.
Action clicks return actual dispatched actions; the harness does not execute
application handlers. See the [cookbook](COOKBOOK.md#7-test-a-retained-component-without-a-window).

There is no fake event loop or implicit clock. Animation stepping, locale/theme
preview matrices and GPU image export are still future work. Default text metrics
are heuristic unless the caller loads fonts.

### Launchpad adoption

AgentM's `platforms/macos-astra/src/composables/launchpad.rs` now calls
`host.reconcile` instead of `host.mount`. A repeated real Launchpad render has
zero recomputed layouts, zero repainted nodes and zero patches. File-save
regressions verify that same-topology literal edits no longer remount.
Unkeyed structural edits retain the existing full-mount fallback. Batch 2 adds
the incremental keyed structural path described below.

## Batch 1: red → green evidence

New tests were run before their corresponding implementation:

- `astra/tests/retained_layout.rs`: initially 3 failures and 1 pass. Width stayed
  at 40 instead of 100, click actions stayed stale, and removing modifiers failed.
  The expanded suite now passes all 6 tests.
- `astra-style-layout/tests/retained_updates.rs`: initially failed to compile
  because `LayoutTree::update` did not exist. Its first 2 tests then passed.
  A third test initially recomputed 4 nodes instead of 2 when a clean sibling
  moved; subtree translation fixed it. All 3 now pass.
- `astra/tests/automatic_reload.rs`: the new report test initially failed to
  compile because `ReloadIssue` and `apply_report` did not exist. Both integration
  tests now pass, with additional two-module/error recovery tests in devtools.
- `astra/tests/test_scene.rs`: failed to compile for the missing testing module
  after fixing a mistaken test API name. Both tests now pass.
- Studio's `repeated_launchpad_frames_reuse_retained_layout_and_paint` initially
  failed its no-remount assertion. It passes after switching the pane to reconcile.

Builds used `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`.
Verified commands:

- Astra: `cargo test --offline --workspace`, with and without
  `--features astra/hot-reload`. Both passed; each retains one ignored doctest.
- Astra: strict workspace/all-targets Clippy passed in both configurations.
- Astra: workspace rustdoc with `RUSTDOCFLAGS="-D warnings"` and hot reload passed.
- Astra: ordinary counter example passed; its second frame reused all 4 nodes
  with zero layout recomputation and zero repainting.
- Studio: `cargo test --offline -q -- --include-ignored --test-threads=1` passed
  43 tests; its hot-reload equivalent passed 44.
- Studio: strict all-targets Clippy passed in both configurations.

An earlier full run exhausted disk space while producing the WGPU executable.
After clearing only generated WGPU package artifacts, the full retry passed.
No native window was launched. Coverage percentage and native pixel parity were
not measured; passing tests are not a claim of complete framework coverage.

## Batch 2: stable identity and node lifetimes

Call sites use ordinary Rust: `text_field("Draft").key(record_id)`. The key is
optional and sibling-local. `astra-widgets` owns matching and monotonically
allocated IDs; callers do not manage counters or state maps. Matching requires
the same parent, key, kind, `field_id` and `scroll_id`. Unkeyed children match by
position. Changing an identity boundary starts a fresh lifetime.

`astra` now performs structural edits incrementally for keyed trees. Surviving
fields keep drafts, selection, undo history, focus and IME preedit state; keyed
scroll containers keep offsets. Removed nodes release field/scroll state,
bindings, style/layout/paint data and semantics, and cancel focus and active
drags. Named controls also reject incompatible state restoration during legacy
full remounts. This is runtime view reconciliation, not structural Rust hot reload.

Standalone lifecycle operations were added in `astra-style-layout` and
`astra-render`, including removal, validated sibling/composition reordering and
erase damage for deleted nodes. Render cache eviction is reported by the
existing culled-node mechanism. Reordering overlapping nodes invalidates paint
so it cannot incorrectly produce a no-op presentation.

Launchpad task and document rows now use stable domain keys. A workspace reorder
keeps the same task target ID, insertion does not remount the pane, and removal
releases the old task's layout and semantics.

### Batch 2 test evidence

- The new key API first failed to compile. After adding the API, 4 of the initial
  5 integration tests failed for remounting, incorrect IDs or leaked field state.
  All **14** tests in `astra/tests/keyed_identity.rs` now pass.
- The suite exercises normalized text/IME events, selection and undo across
  reorder; parent/kind replacement; focus, binding and drag cleanup; scroll
  offsets; translated placeholders; duplicate-key rejection; and unaffected
  toolbar cache reuse. One test checks **64** subset/order cases against fresh
  hit geometry and display commands. Another checks bounded retained counts
  through **50** row replacements. These are count assertions, not RSS benchmarks.
- Render/layout lifecycle tests initially failed on missing APIs (after correcting
  the test's mistaken frame-plan enum name). Render's 2 lifecycle tests and
  layout's expanded 4-test retained-update suite pass.
- A further named-control regression initially retained `"old draft"` after
  replacing a single-line field with a multiline editor. It now starts empty
  and unfocused.
- Studio's `task_rows_keep_domain_identity_through_workspace_reordering`
  initially moved the second task from ID 27 to ID 24. It now preserves the ID.
- Literal reload parsing also checks that editing a direct `.key("record")`
  is rejected as a structural edit, not applied as a display-text override.
- Framework workspace tests pass with and without `astra/hot-reload` (one
  existing ignored doctest in each). Studio passes **44** ordinary tests and
  **45** hot-reload tests, including ignored tests, with serial PTY execution.
- Strict all-targets Clippy passes in both configurations for the framework
  workspace and Studio. Hot-reload workspace rustdoc passes with warnings denied.
  The ordinary counter example still reuses all 4 nodes on its second frame.

No native IME/platform-window behavior or GPU visual parity was verified.

## Batch 3: reload routing, source locations and latency

Wired the existing `ReloadSurface` / `RenderScope` ownership layer into AgentM
Studio and completed the remaining diagnostics/latency pieces in `astra-devtools`:

- `LiveFile` (`live_file/service.rs`, `live_file.rs`) now records the earliest
  watcher notification `Instant` per dirty file and exposes it internally via
  `take_stamped()` while keeping `LiveFile::take()` unchanged.
- `ReloadReport` now carries `first_noticed_at`, `notification_to_apply`, and
  `elapsed_since_notification()` so hosts can measure notification-to-present
  latency after calling `present()`.
- `ReloadRejection` now implements `Display` and carries optional
  `ReloadLocation` (`line`, `column`, `symbol`). Structural `RebuildRequired`
  edits identify the first changed/added/removed item and its 1-based line
  without adding new dependencies; `syn` errors populate line/column whenever
  `span-locations` reports a nonzero line.
- AgentM Studio (`platforms/macos-astra/src/frame.rs`, `lib.rs`) now wraps
  Launchpad builds in `self.launchpad.host.render_scope()`, switches `user_event`
  to `HotReload::apply_report()` + `reload_affected(&report)`, formats rejections
  with location context, and logs notification-to-present time after presenting.

Tests were updated in `crates/astra/tests/reload_surfaces.rs`,
`crates/astra/tests/automatic_reload.rs`, and
`platforms/macos-astra/src/launchpad/tests.rs`. Cargo commands were not executed
directly inside this turn (only staged for local verification).

## Batch 4: per-host resource environments, reactive catalogs and RTL

Delivered per-host localization and direction-aware layout without threading
locale arguments through every component signature or coupling `ResourceKey` to
hot-reload literal slots:

- **`astra-platform` (`i18n.rs`, `i18n_format.rs`):** Added `PartialEq`/`Eq` on
  `StringCatalog`, ordered-locale `lookup_in_locales`/`format_in_locales`,
  `parse_json_locale`, and `placeholder_names`/`validate_placeholders`
  (`PlaceholderMismatch`) to catch missing or extra `{placeholder}` tokens
  against the default locale.
- **`astra-style-layout` (`layout_node.rs`, `layout.rs`, `layout_updates.rs`,
  `flex_layout.rs`):** Added `LayoutTree::set_rtl`/`effective_rtl`, per-node
  `logical_padding` (`LogicalEdges`) and `dir_override` (`Some(false)` = LTR,
  `Some(true)` = RTL), and `cached_rtl` cache invalidation. Flex rows, grids,
  stacks, and logical padding resolve direction identically on fresh mounts and
  retained toggles.
- **`astra-widgets` (`view.rs`, `modifiers.rs`, `scrollbar_style.rs`):** Added
  `.pad_logical(...)`, `.pad_start(...)`, `.pad_end(...)`, `.layout_direction(...)`,
  `.ltr()`, `.rtl()`, `.resource_key(...)`, `.resource_args(...)`, and RTL-aware
  `vertical_track_aligned` / `vertical_thumb_rect_aligned`.
- **`astra` (`resources.rs`, `resource_runtime.rs`, `mount.rs`, `retained.rs`,
  `painter.rs`, `painter/controls.rs`, `scroll.rs`, `text_layout.rs`,
  `text_input.rs`):** Added `ResourceEnv`, `SharedCatalog` (lock-free `Arc`
  snapshots + monotonic revision), `tr(...)` / `tr_args(...)`, and dev-mode
  `CatalogWatcher` reusing `LiveFile`'s shared OS watcher. `AstraApp::render_frame`
  synchronizes `ResourceEnv` via `sync_resource_env()`: unchanged frames and
  edits to unrelated locales do zero layout/paint work; active-locale edits
  remeasure and repaint only affected nodes while updating `SemanticsTree` in
  lockstep; RTL toggles mirror flex/grid/stack geometry, logical text alignment,
  form controls, scrollbars, and BiDi `TextField` caret hit-testing while
  keeping `.ltr()` subtrees (such as code panes) left-to-right.
- **Tests (`crates/astra/tests/resource_env_rtl.rs`, `live_i18n.rs`):** Added
  headless tests covering isolated multi-host locales/directions, zero-work
  repeated frames, `en` → `fr` → `ar` → `en` transitions preserving keyed drafts,
  selection, undo history, focus, IME preedit, and scroll offsets, fresh-vs-
  retained RTL parity + `.ltr()` code-pane overrides, placeholder validation,
  and live JSON catalog reload with malformed-save recovery.

## Batch 5: keyed lazy row builders, bounded materialization and scroll anchoring

Delivered virtualized `LazyColumn` / `LazyRow` containers with O(1) bounded
materialization, top-key scroll anchoring, pinned/focused offscreen lifetimes,
RTL horizontal mirroring, and accessibility scroll actions:

- **`astra-platform` (`accessibility.rs`):** Added `ScrollForward`,
  `ScrollBackward`, and `ScrollToIndex(usize)` variants to `AccessibilityAction`.
- **`astra-widgets` (`virtual_list.rs`, `lazy_controller.rs`, `lib.rs`):**
  Extracted `LazyMetrics` (`stride`, `content_extent`, `max_scroll`) and added
  `LazyListController`, `ScrollAnchor`, and `LazyViewportPlan`. Reconciles the
  anchored top key and intra-row pixel offset across prepends/removals, unions
  `[visible_start..visible_end)` with `pinned_keys` and `focused_index`, and
  provides `scroll_to_index`, `scroll_to_key`, `ensure_visible`, `focus_index`,
  and RTL-aware `handle_key` (`ArrowUp`/`Down`/`Left`/`Right`, `PageUp`/`PageDown`,
  `Home`/`End`).
- **`astra` (`lazy.rs`, `scroll.rs`, `scroll_runtime.rs`, `mount.rs`,
  `retained.rs`, `structural.rs`, `reconcile.rs`, `lib.rs`, `prelude.rs`):**
  Moved `LazyColumn` and `LazyRow` into `crates/astra/src/layout/lazy/` with
  `.spacing(...)`, `.scroll_id(...)`, `.scroll_offset(...)`, `.items(...)`,
  `.items_keyed(...)`, `.items_typed(...)`, and `.items_keyed_typed(...)`, encoding
  materialized indices and transient pending offsets via `LazyMeta`.
  `extract_lazy_pending_offsets` strips transient `|@offset` suffixes before diffing
  so repeated unchanged frames perform zero layout/paint work. `ExtentCache`
  supports `content_type` namespacing so item height measurements are preserved
  per item variant. `collect_rects` positions materialized slots directly by item
  index (reusing `layout_stack`'s right-edge alignment in RTL `LazyRow`),
  `semantics_role_for` reports `SemanticsRole::List`, and
  `AstraApp::dispatch_accessibility_action`, `scroll_offset`,
  `set_scroll_offset`, and `sync_lazy_controller` connect assistive tech and
  external wheel/trackpad scrolling back to `LazyListController`.
- **Tests (`crates/astra/tests/lazy_lists.rs`):** Added headless tests covering
  bounded materialization for 100,000 items + zero-work repeat frames, prepend
  scroll anchoring preserving top-key `y` and `ViewId`, pinned/focused offscreen
  editing state survival and disposal on release, RTL `LazyRow` placement and
  arrow navigation, `content_type` node replacement and extent cache namespacing,
  and `AccessibilityAction::ScrollToIndex`.

## Remaining implementation order

1. Real split-pane children, overlay handles and unified accessible command state.
2. Deterministic animation stepping, environment previews and GPU readback export
   on top of the shared scene.

## Delivery self-check

- Accuracy **4/5**: ordinary/development suites, Clippy and rustdoc pass; native
  pixels and IME behavior were not verified.
- Completeness **3/5**: foundations and keyed structural reconciliation are
  delivered, but the five workstreams above remain.
- Clarity **4/5**: public APIs have cookbook examples; a graphical preview runner
  is not provided yet.
- Actionability **4/5**: Launchpad integration and executable lifetime regressions
  exist; resource environments and automatic repaint routing still require work.
- Conciseness **4/5**: code stays modular and under the file-size limit; the
  retained-property comparison still needs maintaining as modifiers grow.

Overall **3.8/5** against the full roadmap. The next step is per-surface reload
ownership, followed by reactive resource environments—not application workarounds.
