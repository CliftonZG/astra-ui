# Implementation plan: real two-pane `SplitPane`

Status: planning only. No library code is written as part of this document. This plan
turns `SplitPane` from a childless leaf into a resizable two-pane splitter with a visible
divider, an oversized drag handle that consumes zero layout space, RTL-aware movement,
keyboard resizing, drag cancellation, and accessibility. It follows the batch style used in
[`docs/FRAMEWORK_IMPROVEMENTS.md`](../FRAMEWORK_IMPROVEMENTS.md) and the design brief in
[`docs/FRAMEWORK_LESSONS.md`](../FRAMEWORK_LESSONS.md) ("Split panes"). It is the first item
in that doc's "Remaining implementation order".

## 0. Verified current state

- `SplitPane` lives in `submodules/astra-widgets/src/layout/layout_widgets.rs` (the
  `FRAMEWORK_LESSONS.md` link to `src/layout_widgets.rs` is stale; the file moved under
  `layout/`). It has `orientation`, `ratio`, `min_ratio`/`max_ratio`, `collapsed`, plus
  `new`, `bounds`, `set_ratio`, `drag_by(delta_px, total_px)`, `reset`. Its `View::into_node`
  returns a leaf (`leaf_node(next_id, "SplitPane", Some(ratio_string), modifiers)`) with no
  children, so it cannot host panes today.
- Re-exported from `submodules/astra-widgets/src/lib.rs` (`SplitOrientation`, `SplitPane`) and
  surfaced through `astra::prelude` (`crates/astra/src/prelude.rs` re-exports `astra_widgets`).
- Only consumer today: a pure-model unit test in
  `submodules/astra-widgets/tests/material_widgets.rs` (lines ~173-178). No example uses it.

### How containers with real children already work (the patterns to copy)

- **Builder that stores child closures and lowers them** — `VStack`/`HStack`/`ZStack` in
  `submodules/astra-widgets/src/widgets/controls.rs`. Each stores
  `Vec<Box<dyn FnOnce(&mut u64) -> ViewNode>>`, `push`es a child builder, and in `into_node`
  allocates its own id first, then calls each child builder with the shared `next_id`.
- **Container that emits children and encodes layout metadata in `label`** — `LazyColumn` in
  `crates/astra/src/layout/lazy/column.rs`. It emits real child `ViewNode`s and stores a
  compact `ScrollSpec`/`LazyMeta` string in `label` that the `astra` crate decodes.
- **Overlap/zero-extra-extent layout** — `LayoutNode::stack` lowered by
  `build_layout` in `crates/astra/src/layout/reconcile.rs` for `ZStack`/`Container`/`Box`.
  `layout_stack` in `submodules/astra-style-layout/src/layout_sys/layout.rs` places every child
  at the same origin and sizes the parent to the max child, so an overlaid child adds no space.
- **RTL** — `LayoutTree::set_rtl`/`effective_rtl`, `dir_override`, `LogicalEdges`, and
  `.ltr()`/`.rtl()` from Batch 4; `collect_rects` in
  `crates/astra/src/layout/scroll_geometry.rs` already mirrors `LazyRow` placement in RTL.
- **Lowering, semantics, hit-testing** — `crates/astra/src/layout/mount.rs`
  (`lower_single_node`), `crates/astra/src/layout/reconcile.rs` (`build_layout`,
  `semantics_role_for`, `diff_same_topology`/`node_patch`), and
  `crates/astra/src/runtime/hit_test.rs` (`collect_targets`, interactive/focusable kind lists).
- **Input dispatch** — `crates/astra/src/runtime/events.rs` (`dispatch_event`,
  `dispatch_key_down`), `crates/astra/src/lib.rs` (`handle_scroll`, `pointer_move`,
  `pointer_click`), and scroll/accessibility handlers in
  `crates/astra/src/layout/scroll_runtime.rs` (`dispatch_accessibility_action`, `scroll_offset`,
  `set_scroll_offset`). There is no pointer-drag capture path for non-text widgets yet;
  `dragging_text_id` is the only existing drag capture.
- **Paint** — `crates/astra/src/paint/painter.rs` already has `"Divider"` (horizontal hairline)
  and `"VDivider"` (vertical hairline) kinds we can reuse for the visible divider.
- **Accessibility types** — `submodules/astra-platform/src/os_services/accessibility.rs`:
  `SemanticsRole` has no splitter/separator variant yet; `AccessibilityAction` already has
  `Increment`/`Decrement` (natural fit for divider resize) plus `Focus`.
- **Headless harness** — `crates/astra/src/testing.rs` (`TestScene`) and
  `crates/astra/src/host.rs` (`DeclarativeHost`): `mount` then `reconcile`, with
  `hit_targets`, `semantics`, `display_list`, and `FrameProfile` observable per frame.

## 1. Design decisions (grounded in the above)

### 1.1 Node shape: `SplitPane` emits a `stack` of exactly three children

`SplitPane::into_node` will emit its own node with **three** ordered children:

1. **leading pane** (built by the caller),
2. **trailing pane** (built by the caller),
3. a **divider overlay** node of kind `"SplitDivider"`.

Rationale: a dedicated `"SplitPane"` kind laid out as a *stack* (overlap, size = max child)
lets the overlay divider sit on top of the two panes without consuming layout space, matching
the requirement "panes together fill 100%" and "zero space consumed by the overlay". The two
panes are explicitly sized by `astra` from the parent rect and `ratio` (see 1.3), so they do
not rely on flex distribution. The divider is positioned by `astra` at the computed boundary.

`label` on the `SplitPane` node carries a compact, decodable `SplitSpec` string (orientation,
ratio, min_ratio, max_ratio, collapsed, divider thickness, handle thickness), mirroring how
`ScrollSpec` rides on `label`. This keeps all geometry inputs in one place for both fresh mount
and retained reconcile, satisfying the "retained == fresh" invariant.

### 1.2 Public API surface (`astra-widgets`)

**Decision (RESOLVED): panes are supplied at construction, not via a `.panes(..)` setter.** A
`SplitPane` is fixed-arity (exactly two panes), so both panes are required arguments of the
constructor. The chained modifiers carry only configuration (ratio, divider style, min extents,
keyboard step, resize action). This is more compile-time-safe than a post-construction setter:
it is impossible to forget a pane, and the builder never needs an `Option<ViewNode>`
placeholder for a missing child.

Keep the existing serializable model methods on `SplitPane` (`new`, `bounds`, `set_ratio`,
`drag_by`, `reset`, `orientation`, `ratio`, `min_ratio`, `max_ratio`, `collapsed`) unchanged for
source compatibility with the existing test. The model stays a plain `Serialize`/`Clone`/
`PartialEq` struct. The new `SplitPaneView` builder wraps that model, carries the two child
builders (boxed `FnOnce(&mut u64) -> ViewNode`, as `VStack`/`HStack` do) plus `DividerStyle` and
options, and implements `View`.

Primary constructors (free functions, prelude-exported):

```rust
// submodules/astra-widgets/src/layout/split_pane.rs (new file; see section 2)

/// Horizontal split: `leading` is the logical-start pane (left in LTR), `trailing` is the
/// logical-end pane (right in LTR). Both panes are required and passed by value.
#[must_use]
pub fn hsplit<L, T>(leading: L, trailing: T) -> SplitPaneView
where
    L: View + 'static,
    T: View + 'static;

/// Vertical split: `top` is the upper pane, `bottom` is the lower pane. Both required.
#[must_use]
pub fn vsplit<T, B>(top: T, bottom: B) -> SplitPaneView
where
    T: View + 'static,
    B: View + 'static;

/// Dynamic-orientation escape hatch for when orientation is only known at runtime.
/// `leading`/`trailing` follow the Horizontal convention; for Vertical, `leading` is the
/// top pane and `trailing` is the bottom pane.
#[must_use]
pub fn split_pane<L, T>(orientation: SplitOrientation, leading: L, trailing: T) -> SplitPaneView
where
    L: View + 'static,
    T: View + 'static;
```

Chained configuration modifiers, all on `SplitPaneView` and all `#[must_use]`:

```rust
impl SplitPaneView {
    /// Initial split ratio of the leading/top pane. Defaults to 0.5. Clamped to the
    /// configured min/max (and min-extent constraints) at layout time.
    #[must_use]
    pub fn ratio(self, ratio: f32) -> Self;

    /// Minimum logical extents (px) along the split axis for each pane; the ratio is clamped
    /// so neither pane falls below its minimum at layout time. Defaults to 0.0 / 0.0.
    #[must_use]
    pub fn min_extents(self, leading_px: f32, trailing_px: f32) -> Self;

    /// Divider appearance and hit sizing. `thickness` is the drawn divider (px); `handle`
    /// is the (larger) pointer hit width (px). Defaults: thickness 1.0, handle 8.0.
    #[must_use]
    pub fn divider(self, style: DividerStyle) -> Self;

    /// Keyboard step as a fraction of the split extent (default 0.02 = 2% per arrow press).
    #[must_use]
    pub fn keyboard_step(self, fraction: f32) -> Self;

    /// Action id routed when the divider ratio changes (optional; see section 1.5).
    #[must_use]
    pub fn on_resize_id(self, id: impl Into<String>) -> Self;
}
```

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DividerStyle {
    pub thickness: f32,  // drawn hairline/line width
    pub handle: f32,     // pointer hit-target width (>= thickness); overlay, zero layout space
}
impl Default for DividerStyle { /* thickness: 1.0, handle: 8.0 */ }
```

Call-site shape (children first, configuration chained after):

```rust,ignore
// ignore: illustrative call site; compiled form lives in the cookbook recipe (section 6).
hsplit(
    col![/* file tree */],
    col![/* editor   */],
)
.ratio(0.33)
.min_extents(160.0, 240.0)
.divider(DividerStyle { thickness: 1.0, handle: 8.0 })
.size(width, height)
```

**Design rationale (RESOLVED).** Stacks use `VStack::new(spacing).push(child)` /
`HStack::new(spacing).push(child)` ("config-first, children-via-method") because they are
variadic: a stack holds `0..N` children and Rust has no `@ViewBuilder` equivalent to collect a
variable list of heterogeneous children into a constructor. A `SplitPane` is different: it is
fixed-arity (exactly two children), so both panes are required at construction. Passing them to
`hsplit`/`vsplit` directly is more compile-time-safe (a missing pane is a compile error, and no
`Option<ViewNode>` placeholder is ever needed) and is closer to the project's documented
SwiftUI-style direction — see the explicit "SwiftUI-style modifiers" wording in
`astra-style-layout` (`Cargo.toml` description and `README.md`), the "SwiftUI/Compose-style
widgets" wording in `astra-widgets` (`Cargo.toml` description and `README.md`), and the
root `README.md` capabilities table.

**Honest consistency trade-off.** This children-at-construction shape differs from the
`VStack::new(spacing).push(..)` ("config-first, children-via-method") pattern the variadic
stacks use. We accept the small inconsistency because the arity differs: a splitter is always
exactly two panes, so there is no variadic list to collect, and making the two panes required
constructor arguments buys compile-time safety that the setter form cannot.

Builder split: `SplitPane` (the serializable model, unchanged) stays a plain struct; the new
`SplitPaneView` holds the two boxed pane closures + `DividerStyle` + options and implements
`View`. The `hsplit`/`vsplit`/`split_pane` free functions build the model and wrap it in a
`SplitPaneView`. This keeps the model `Serialize`/`Clone`/`PartialEq` (closures are not
serializable) and matches how `lazy_column(..)` returns a builder.

### 1.3 Geometry and clamping (owned by `astra`, not the widget)

The `astra` crate computes pane rects from the parent `SplitPane` rect + decoded `SplitSpec`,
analogous to how `collect_rects` positions lazy slots. Add a small pure helper (new module
`crates/astra/src/layout/split.rs`) that, given the parent rect, orientation, effective RTL,
ratio, min extents, and divider thickness, returns `(leading_rect, trailing_rect,
divider_rect, handle_rect)`:

- Split extent = parent width (Horizontal) or height (Vertical).
- Boundary px = `clamp(ratio * extent, leading_min, extent - trailing_min)`; if the two minima
  cannot both fit, bias to an even split and document that constraints win over `ratio`.
- The divider is drawn as a `thickness`-wide strip centered on the boundary; **panes sum to the
  full extent** (the divider overlaps the boundary and does not subtract from pane widths),
  satisfying "panes together fill 100%".
- The handle rect is `handle`-wide centered on the boundary (>= thickness), produced as an
  overlay hit target only. Because the `SplitPane` node is a `stack`, the divider child's own
  layout size does not push the panes; `astra` overrides the three child rects directly in the
  geometry pass (same mechanism `collect_rects` already uses to place children by index).
- **RTL (Horizontal only):** when `effective_rtl(split_id)` is true, mirror the boundary so a
  rightward drag moves the boundary the mirrored way. Reuse the `is_rtl` branch pattern from
  `collect_rects` (LazyRow) and `layout_stack`. Vertical splits are unaffected by direction.
- **Zoom/scale factor (85%-135%):** all math is in logical px against the parent rect, which
  already carries the scale factor via `Constraints`; no device-pixel assumptions. Tests
  resize the scene across the range and assert ratio-proportional boundaries.

### 1.4 Lowering, semantics, paint

- `build_layout` (`reconcile.rs`): add `"SplitPane" => LayoutNode::stack(node.id.0)` and
  `"SplitDivider" => LayoutNode::leaf(..)`; apply layout modifiers as usual. The explicit
  per-child rect override happens in the geometry pass (1.3), not flex.
- `semantics_role_for` (`reconcile.rs`): map `"SplitDivider"` to the new
  `SemanticsRole::Splitter` (section 2.1). The `SplitPane` node itself stays `Group`.
- Divider label encodes orientation so paint picks hairline direction; **reuse the existing
  `"Divider"`/`"VDivider"` draw code** in `painter.rs` by routing `"SplitDivider"` into the same
  hairline branch (horizontal split → vertical hairline, and vice versa), extended to honor
  `thickness` (thin filled rect when `thickness > 1.0`).
- Hit-testing (`hit_test.rs`): add `"SplitDivider"` to the interactive **and** focusable kind
  lists so the handle is clickable, hoverable (resize cursor), draggable, and Tab-focusable for
  keyboard resize. The handle rect (not the thin divider) is what `collect_targets` receives,
  because `astra` writes the handle rect as the divider child's rect in `last_rects`.

### 1.5 Input integration (no product behavior hardcoded)

All gestures go through the existing single entry point `AstraApp::dispatch_event`
(`events.rs`) and a new generic non-text drag-capture field on `AstraApp`, mirroring
`dragging_text_id`:

- Add `dragging_split_id: Option<u64>` and `split_drag_origin: Option<(f32, f32, f32)>`
  (pointer start + pre-drag ratio) to `AstraApp` (`lib.rs`). Reset them in `reset()` and on
  full remount (same places `dragging_text_id` is cleared in `mount.rs`/`lib.rs`).
- `PointerDown`: if the hit target is a `"SplitDivider"`, record `dragging_split_id`, capture
  the pre-drag ratio from the node's decoded `SplitSpec`, and mark handled. (Check this before
  the text-field branch.)
- `PointerMove`: if `dragging_split_id` is set, compute the delta along the split axis
  (mirrored for RTL Horizontal), convert to a ratio via the parent extent, clamp with min
  extents, write the new ratio into the retained `SplitPane` node's `label` (so a reconcile is
  not required to see the drag), update the three child rects via the geometry helper, mark the
  pane + divider paint-dirty, and rebuild that subtree's hit rects. Return `needs_redraw`.
  **`on_resize_id` emits live on drag move (RESOLVED):** when `on_resize_id` is set, return it
  as the outcome action on **every** drag-move frame where the *clamped* ratio actually changed
  from the previous frame. If the clamped ratio is unchanged (pointer idle, or the drag is
  pinned against a clamp bound), emit nothing and do no work, preserving the zero-work
  invariant. Do **not** defer the action to release. A quiet/debounced variant, if ever wanted,
  would be a separate `on_resize_end_id` and is explicitly out of scope for v1. Keyboard and
  accessibility steps follow the same rule: emit `on_resize_id` only when the clamped ratio
  changed.
- `PointerUp`: clear `dragging_split_id`/`split_drag_origin`.
- `KeyDown` while a `"SplitDivider"` is focused: `ArrowLeft`/`ArrowRight` (Horizontal, RTL-aware)
  and `ArrowUp`/`ArrowDown` (Vertical) adjust ratio by `keyboard_step`; `Home`/`End` jump to
  min/max; `Escape` cancels an in-progress drag and restores `split_drag_origin`'s ratio. This
  slots into `dispatch_key_down` alongside the existing `Escape`/arrow handling, *before* the
  text-field branch and guarded by "focused node kind == SplitDivider".
- Accessibility: `dispatch_accessibility_action` (`scroll_runtime.rs`) handles
  `Increment`/`Decrement` for a `"SplitDivider"` node by stepping the ratio by `keyboard_step`,
  returning `needs_redraw`. `Focus` already works via the generic path.

The widget never decides detents, docking, or snap behavior; it only exposes ratio, bounds, and
an optional `on_resize_id`. Magnetic detents and dock policy stay in product design engines
(e.g. `pane_grid.rs`/`dock.rs` consumers), per the brief.

### 1.6 Incremental-frame invariant

The decoded `SplitSpec` on `label` is canonical and deterministic, so a repeated unchanged
frame diffs equal in `diff_same_topology`/`node_patch` and does zero layout/paint work. Drag
updates mutate only the retained node's `label` + affected rects, never remount. Because the
divider ratio lives in `label` (like lazy offsets live in `LazyMeta`), confirm `node_patch`
treats a `SplitPane` `label` change as paint+layout but **not** a structural remount, and that
an unchanged `label` is byte-identical across frames (format with fixed precision like
`ScrollSpec::encode`'s `{:.1}`; pick a precision that round-trips the clamped ratio — propose
`{:.4}` for ratio to avoid drift, validated by a repeat-frame test).

## 2. File-by-file change map (respecting <= 500 lines/file and folder grouping in AGENTS.md)

`layout_widgets.rs` is currently ~360 lines; adding the two-child builder + `DividerStyle` +
`SplitPaneView` would push it over 500 and mix concerns. **Extract split-pane code into a new
file** and keep the folder-grouping rule.

### 2.1 `submodules/astra-platform`
- `src/os_services/accessibility.rs`: add a single `SemanticsRole::Splitter` variant to the
  existing enum (currently `Window`, `Group`, `Text`, `Button`, `TextField`, `Checkbox`,
  `Switch`, `Slider`, `List`, `ListItem`). **Do not add `Separator`** (RESOLVED).
  `Splitter` maps to interactive, resizable dividers in platform a11y trees (macOS AX split
  group / AccessKit `Splitter` / ARIA `role="separator"` with `aria-valuenow` on a focusable
  resize handle). Static, non-interactive separators are out of scope for v1, so no
  `Separator` variant is introduced. This is the only platform change. No new drag type is
  needed — `Increment`/`Decrement` already exist.

### 2.2 `submodules/astra-widgets`
- **New** `src/layout/split_pane.rs`: move `SplitOrientation` + `SplitPane` out of
  `layout_widgets.rs`; add `DividerStyle`, `SplitPaneView`, the `hsplit()`/`vsplit()`/
  `split_pane()` free-fn constructors, the chained `ratio/min_extents/divider/keyboard_step/
  on_resize_id` modifier methods on `SplitPaneView`, and `impl View for SplitPaneView` emitting
  the three-child `"SplitPane"` node with an encoded `SplitSpec` label and a `"SplitDivider"`
  child. Add a `SplitSpec` encode/decode pair here (string form), kept dependency-free. Keep
  the file < 500 lines; if it grows, split the model (`split_model.rs`) from the view builder
  (`split_pane.rs`).
- `src/layout/layout_widgets.rs`: remove the moved `SplitOrientation`/`SplitPane` definitions.
- `src/layout/mod.rs`: add `pub mod split_pane;`.
- `src/lib.rs`: update the `pub use layout_widgets::{..}` line (drop `SplitOrientation`,
  `SplitPane`) and add `pub use split_pane::{DividerStyle, SplitOrientation, SplitPane,
  SplitPaneView, hsplit, split_pane, vsplit};`. Keep the crate-root re-export names stable
  (per AGENTS.md).

### 2.3 `submodules/astra-style-layout`
- No new API strictly required: `SplitPane` lowers to the existing `stack` layout, and the
  divider to a `leaf`. If a cleaner dedicated layout is wanted later, that is a follow-up; v1
  uses stack + per-child rect override to keep the change small. (Document this explicitly so a
  reviewer does not expect a new flex mode.)

### 2.4 `crates/astra`
- **New** `src/layout/split.rs`: pure geometry helper `split_rects(parent, spec, is_rtl) ->
  SplitRects { leading, trailing, divider, handle }` + `SplitSpec` re-decode shim if not reused
  from widgets. Unit-tested in-file.
- `src/layout/reconcile.rs`: `build_layout` adds `"SplitPane" => stack`, `"SplitDivider" =>
  leaf`; `semantics_role_for` maps `"SplitDivider" => SemanticsRole::Splitter`. Confirm
  `node_patch` classifies `SplitPane` label changes correctly (see 1.6).
- `src/layout/scroll_geometry.rs` (or the new `split.rs`): in `collect_rects`, add a
  `"SplitPane"` branch that overrides its three children's rects using `split_rects` instead of
  the default stack positions, so the handle rect (not the thin divider) reaches hit-testing and
  the panes fill 100%. This mirrors the existing `LazyColumn`/`LazyRow` special-case branch.
- `src/runtime/hit_test.rs`: add `"SplitDivider"` to the interactive + focusable kind matches.
- `src/paint/painter.rs`: route `"SplitDivider"` into the existing hairline branch (pick
  horizontal/vertical from the encoded orientation) honoring `thickness`.
- `src/runtime/events.rs`: add `SplitDivider` pointer-drag capture + arrow/Home/End/Escape
  keyboard handling (section 1.5), guarded by focused/hit node kind.
- `src/layout/scroll_runtime.rs`: extend `dispatch_accessibility_action` with
  `Increment`/`Decrement` for `"SplitDivider"`.
- `src/lib.rs`: add `dragging_split_id` + `split_drag_origin` fields, init/reset them, and a
  small helper `apply_split_drag`/`set_split_ratio(node_id, ratio)` that rewrites the label and
  refreshes rects (keep each fn one job; watch the 500-line limit — `lib.rs` is ~420 lines, so
  put the drag helpers in `events.rs` or a new `src/layout/split.rs` rather than `lib.rs`).
  **Unmount cleanup:** when the `SplitPane` node is removed during reconcile, clear
  `dragging_split_id`/`split_drag_origin` in the same removal-cleanup path where
  `dragging_text_id` is cleared (`mount.rs`/`lib.rs`), so a stale capture cannot outlive the
  node. Also clear them in `reset()`.
- `src/prelude.rs`: ensure `hsplit`, `vsplit`, `split_pane`, `SplitPane`, `SplitOrientation`,
  `DividerStyle`, `SplitPaneView` are re-exported through the `astra_widgets` re-export (add
  names if the glob does not already cover them).

### 2.5 Examples / docs
- `crates/astra/examples/settings_panel.rs` (headless) or a new tiny headless example: add a
  split-pane usage (e.g. `hsplit(.., ..).ratio(..)`) so `cargo run --example counter` stays
  untouched but the API is exercised by an example. Prefer extending `settings_panel` to avoid a
  new gate target.
- `docs/COOKBOOK.md`: new recipe (section 6).

## 3. Task breakdown (ordered; each step red -> green and independently testable)

Follows the `FRAMEWORK_IMPROVEMENTS.md` batch style: write the failing test first, then the
implementation, then run the full gate.

**FEAT-A — Environment baseline.** Confirm the toolchain and the full gate are green before any
change, using the pinned-toolchain env (section 5). Record baseline pass. (No code.)

**FEAT-B — Widget API + node shape (astra-widgets, astra-platform).**
1. Red: add a new `split_pane.rs` test asserting `hsplit(a, b).into_node()` and
   `vsplit(a, b).into_node()` each yield a `"SplitPane"` node with exactly 3 children whose
   kinds are `[pane, pane, "SplitDivider"]`; that `split_pane(orientation, a, b)` honors the
   runtime orientation; that `.ratio(..)` defaults to `0.5` and is clamped to min/max; and that
   `SplitSpec` round-trips via label. Also a `astra-widgets` unit test for `DividerStyle`
   defaults and ratio/min clamping.
2. Green: create `split_pane.rs`, move the model, add `SplitPaneView`, `DividerStyle`, the
   `hsplit`/`vsplit`/`split_pane` free fns, the `ratio`/`min_extents`/`divider`/`keyboard_step`/
   `on_resize_id` modifiers, `SplitSpec` encode/decode; add `SemanticsRole::Splitter`; wire
   re-exports (`hsplit`, `vsplit`, `split_pane`, and the types).
3. Keep the existing `material_widgets.rs` model test passing unchanged (API compatibility).

**FEAT-C — Layout + geometry + paint (astra).**
1. Red (the headline invariant): `crates/astra/tests/split_pane.rs::retained_matches_fresh` —
   two panes at a given ratio produce child hit rectangles equal between `reconcile` (after an
   edit) and a fresh `mount`, per the framework's retained==fresh rule (model on the
   `retained_geometry_matches_fresh_mount` probe in `FRAMEWORK_LESSONS.md`). Assert the two pane
   rects sum to the full split extent and the handle rect width > drawn divider thickness while
   the divider consumes zero layout space.
2. Green: `build_layout`/`semantics_role_for` kinds, `split.rs` geometry helper, `collect_rects`
   `"SplitPane"` override, `painter.rs` `"SplitDivider"` hairline, `hit_test.rs` kind lists.
3. Zoom test: resize scene across 85%-135% and assert ratio-proportional boundaries.
4. Incremental-frame test: render the same split twice; assert the second frame has
   `layouts_recomputed == 0` and `nodes_repainted == 0` (as `FRAMEWORK_IMPROVEMENTS.md` does).

**FEAT-D — Pointer drag + keyboard + cancel + RTL + accessibility + nesting (astra).**
1. Red: tests for drag changes ratio and re-lays out both panes; drag past bounds clamps; min
   extents respected; `Escape` mid-drag restores pre-drag ratio; `ArrowLeft/Right` (and RTL
   mirrored) and `ArrowUp/Down` change ratio by `keyboard_step`; `Increment`/`Decrement`
   accessibility action steps ratio; divider semantics expose `Splitter` role + label + state.
   Add the live-on-change `on_resize_id` test (`on_resize_emits_on_change_only`): each drag-move
   frame that changes the clamped ratio emits exactly one `on_resize_id` action; a drag-move
   frame with an unchanged clamped ratio (idle pointer, or pinned at a clamp bound) emits none.
   Add the **required** nesting test (`nested_split_isolated`, see section 4) and the unmount
   drag-state cleanup test (`unmount_clears_dragging_split_id`).
2. Green: `AstraApp` drag fields + helpers; `events.rs` pointer-drag + key handling emitting
   `on_resize_id` only on a changed clamped ratio; `scroll_runtime.rs` accessibility
   `Increment`/`Decrement`; RTL mirroring via `effective_rtl`; clear `dragging_split_id`/
   `split_drag_origin` on unmount alongside the existing removal cleanup.

**FEAT-E — Example + docs.**
1. Extend `settings_panel.rs` with a split-pane usage; add the COOKBOOK recipe (section 6).
2. Run the full gate including `RUSTDOCFLAGS="-D warnings" cargo doc` so the doctest compiles.

Each FEAT ends by running the full four-command gate on Linux (section 5). FEAT-A..E are
sequential (each depends on the previous). Within FEAT-C and FEAT-D the individual tests are
independent and may be written in any order.

## 4. Tests to add/extend and their assertions

New file **`crates/astra/tests/split_pane.rs`** (headless, `TestScene`/`DeclarativeHost`):
- `two_panes_layout_at_ratio`: panes at ratio R produce expected child rects; panes sum to full
  extent; divider is thin, handle is wider and overlaid (zero layout space).
- `retained_matches_fresh`: after editing ratio via `reconcile`, child hit rects == a fresh
  `mount` at the same ratio (the core invariant from `FRAMEWORK_LESSONS.md`).
- `drag_changes_ratio_and_relayouts`: `PointerDown` on handle + `PointerMove` moves the
  boundary and both panes; `PointerUp` ends capture.
- `drag_clamps_at_bounds` and `min_extents_respected`.
- `escape_cancels_drag_restores_ratio`.
- `on_resize_emits_on_change_only`: with `on_resize_id` set, every drag-move frame that changes
  the clamped ratio emits exactly one resize action carrying that id; a drag-move frame whose
  clamped ratio is unchanged (idle pointer, or pinned against a clamp bound) emits no action and
  does no layout/paint work. (Confirms live-on-change, not on-release, emission.)
- `keyboard_resize_steps_ratio` (Horizontal + Vertical) and `home_end_jump_to_bounds`.
- `rtl_horizontal_mirrors_movement`: with `resource_env` RTL, a rightward drag moves the
  boundary the mirrored way; `.ltr()` subtree override still laid out LTR.
- `zoom_85_to_135_keeps_ratio`: resize across the range; boundary stays proportional.
- `repeat_frame_zero_work`: second identical frame recomputes 0 layouts, repaints 0 nodes
  (`layouts_recomputed == 0`, `nodes_repainted == 0`), including when the ratio is encoded in
  the `label` — assert the encoded `SplitSpec`/ratio string is byte-identical across the two
  frames.
- `nested_split_isolated` (**required in v1, not deferred**): build a horizontal `hsplit` whose
  trailing pane is a vertical `vsplit`. Assert that (a) the outer and inner dividers are
  distinct hit targets, each mapping to its own `SplitPane` node; (b) dragging the inner
  (vertical) divider changes only the inner split's child rects and leaves the outer split's two
  child rects and its divider/handle hit target unchanged; (c) dragging the outer divider does
  not hijack or corrupt the inner split's child rects or hit targets; (d) each divider's hit
  target resolves to the correct split id (no cross-talk between the two `dragging_split_id`
  captures).
- `unmount_clears_dragging_split_id`: begin a divider drag (so `dragging_split_id`/
  `split_drag_origin` are set), then reconcile to a tree where the `SplitPane` node is removed;
  assert both fields are cleared, alongside the existing removal cleanup (the same places
  `dragging_text_id` is cleared).
- `divider_accessibility`: semantics node for the divider has `SemanticsRole::Splitter`, a
  label, and reflects ratio/state; `Increment`/`Decrement` step the ratio.

Extend **`submodules/astra-widgets/tests/material_widgets.rs`**: keep the existing model test;
add `DividerStyle` default, `.ratio(..)` default of `0.5` + clamping, and `hsplit`/`vsplit`
child-count/round-trip assertions at the model level (no `astra` runtime).

In-file unit tests: `split.rs` geometry helper (boundary clamp, RTL mirror, min-extent bias);
`split_pane.rs` `SplitSpec` encode/decode round-trip and label stability.

## 5. Verification gate (must pass on Linux)

Use the pinned-toolchain env (rustup cannot sync here; read-only FS):

```sh
export PATH="$HOME/.cargo/bin:$PATH" \
  RUSTUP_TOOLCHAIN=1.92.0-x86_64-unknown-linux-gnu \
  CARGO_HOME=/tmp/cargo-home \
  CARGO_TARGET_DIR=/tmp/astra-target
cargo test --workspace --locked \
  && cargo run --example counter --locked \
  && cargo clippy --all-targets --locked -- -D warnings \
  && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked
```

`cargo 1.92.0` was confirmed available and `cargo build -p astra-widgets --locked` compiled
cleanly in this environment. `Cargo.lock` is committed; keep `--locked`. No snapshot/generated
files are involved.

## 6. Docs: COOKBOOK recipe

Add a numbered recipe to `docs/COOKBOOK.md` ("Resizable split pane") after the existing
entries, matching their style. Because every `rust` block in `docs/*.md` compiles as a doctest
wired into `astra-app` (AGENTS.md), the snippet must build against the real public API:

- Use `use astra::prelude::*;` and the blessed builders.
- Show `hsplit(col![..], col![..]).ratio(0.33).min_extents(..).divider(..).size(w, h)` (children
  first, configuration chained after) and how to persist the ratio via `on_resize_id` or a
  `signal`. Note that `vsplit(top, bottom)` is the vertical form and
  `split_pane(orientation, leading, trailing)` is the dynamic-orientation escape hatch.
- When describing `on_resize_id`, state that the action fires live on every drag-move frame
  where the clamped ratio changes (not just on release), so a persistence handler sees each
  distinct ratio.
- Mark it plain `rust` (compiled) if it is windowless and constructs only a `View`/`TestScene`.
  If it needs `run_app`/a window, mark it `rust,no_run` (as the README counter does) or
  `rust,ignore` with a one-line reason, per the docs-are-code rule.
- Keep keyboard/drag/accessibility behavior described in prose (not asserted in the doctest) to
  keep the block short and deterministic.

## 7. Risks, open questions, maintainer sign-off

1. **API shape — RESOLVED: children at construction via `hsplit`/`vsplit`/`split_pane`, ratio
   as a chained `.ratio(f32)` (default `0.5`).** Panes are required constructor arguments passed
   by value (`impl View`); configuration is chained after. Rejected the `.panes(..)` setter and
   the `.leading(..).trailing(..)` form. Rationale: a `SplitPane` is fixed-arity (exactly two
   panes), so unlike the variadic stacks (`VStack::new(spacing).push(..)`) there is no list to
   collect; requiring both panes at construction is more compile-time-safe (no forgotten pane,
   no `Option<ViewNode>` placeholder) and closer to the project's documented SwiftUI-style
   direction. Honest trade-off: this differs from the stacks' "config-first, children-via-
   method" ergonomics; accepted because arity differs. See section 1.2.
2. **Nesting in v1 — RESOLVED: required, with a dedicated test (not deferred).** `SplitPane`
   nested inside `SplitPane` is supported, and `nested_split_isolated` (section 4) is a required
   v1 test: a vertical `vsplit` inside the trailing pane of a horizontal `hsplit`, asserting the
   inner drag does not corrupt or hijack the outer divider's child rects or hit targets and that
   each divider's hit target maps to the correct split. The "test deferred" language is removed.
3. **`SemanticsRole` addition — RESOLVED: `Splitter` only.** No `Separator` variant.
   `Splitter` maps to interactive resizable dividers in platform a11y trees (macOS AX /
   AccessKit / ARIA); static separators are out of scope for v1. See section 2.1.
4. **Drag-capture generalization:** we add `dragging_split_id` rather than refactoring
   `dragging_text_id` into a unified capture enum. A future refactor could unify them; flagged
   so a reviewer does not expect it now (YAGNI). The new capture must be cleared on unmount and
   in `reset()`, alongside the existing `dragging_text_id` cleanup (sections 1.5, 2.4).
5. **`on_resize_id` timing — RESOLVED: live on drag move, change-gated.** The action is emitted
   on every drag-move frame where the clamped ratio actually changed, and not at all on
   unchanged/idle frames (preserving the zero-work invariant). It is **not** deferred to
   release. A quiet/debounced hook, if wanted later, would be a separate `on_resize_end_id` and
   is out of scope for v1. Validated by `on_resize_emits_on_change_only` (section 4).
6. **Ratio label precision:** must be byte-stable across identical frames for the zero-work
   invariant. Proposed `{:.4}`; validated by `repeat_frame_zero_work`, which asserts the encoded
   ratio/`SplitSpec` string is byte-identical across two identical frames.
7. **Style-layout scope:** v1 deliberately reuses `stack` + rect override instead of a new flex
   mode in `astra-style-layout`. Confirm this is acceptable vs a dedicated layout node.
8. **File-size discipline:** `layout_widgets.rs` and `lib.rs` are near limits; the plan extracts
   split code into new files precisely to stay under 500 lines. Keep drag helpers out of
   `lib.rs`.
