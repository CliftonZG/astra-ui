# Implementation plan: real, interactive, serializable Dock layout (P5)

> **Implementation status (P5 landed).** FEAT-A…F all shipped on `feat/dock-layout`, including
> FEAT-E (draggable tabs: reorder, move across panes, edge-split) and its keyboard subset
> (`Ctrl+Arrow` reorder, `Ctrl+Shift+Arrow` move to adjacent pane). The full Linux gate is green.
> **Deferred to P5.1** (as flagged in §1.5 / §7): keyboard *edge-dock* (split-out via keyboard) and
> a dedicated `Tab`/`TabList` `SemanticsRole` for richer AT; v1 reuses `List`/`ListItem`/`Splitter`.
> The keyboard `Ctrl+Shift+Arrow` move reports a directional `movetab:..->next|prev` action that the
> caller resolves against its own model (the dock does not compute the destination pane); a future
> P5.1 can resolve the adjacent pane in-engine.

Status: planning only. No library code is written as part of this document. This plan turns the
existing, well-tested but unrendered dock **model** into a real docking **UI**: panes positioned
by the model, a tab bar per pane, tab activation and close through the unified command path,
resizable dividers that reuse the P0 `SplitPane` drag machinery, draggable tabs (reorder, move
across panes, split-out on an edge drop), nested splits, and full JSON serialization so a layout
round-trips. It follows the batch style of [`docs/plans/splitpane.md`](./splitpane.md) and the
design brief in [`docs/FRAMEWORK_LESSONS.md`](../FRAMEWORK_LESSONS.md) ("Split panes" /
product-specific dock policy), and builds on the merged P0–P4 work.

All file and line references are to the tree as read during planning. Where a public-API name or
a behavioral default is picked here (the maintainer is away), it is marked **RESOLVED (ratify in
review)** so it can be changed without reopening the design.

---

## 0. Verified current state (read, do not rewrite)

### 0.1 The model already exists and is tested

- `submodules/astra-widgets/src/layout/dock.rs` - `DockLayout<T>` over a `PaneGrid`, with a
  `BTreeMap<PaneId, DockPanel<T>>`. `DockPanel<T> { tabs: Vec<T>, active: Option<T> }`.
  Methods: `new(tabs) -> (Self, PaneId)`, `panel(id)`, `panel_count()`, `find_tab(&T)`,
  `add_tab(panel, T) -> bool`, `activate(&T) -> bool`, `close_tab(&T) -> bool`,
  `move_tab(&T, to, index) -> bool`, `split_with_tab(&T, axis) -> Option<PaneId>`,
  `layout(bounds: PaneRect) -> Vec<(PaneId, PaneRect)>`. Invariants (proven by the in-file test
  `dock_splits_moves_reorders_and_closes_empty_panels`): tabs are unique across the whole layout;
  closing/moving-out the last tab closes its pane unless it is the only pane; `split_with_tab`
  needs a panel with ≥2 tabs. **Bound: `impl<T: Clone + PartialEq>`.**
- `submodules/astra-widgets/src/layout/pane_grid.rs` - `PaneGrid` (private binary-tree `Node`
  with `Pane`/`Split { axis, ratio, a, b }`), `next_id: u64`, `maximized: Option<PaneId>`.
  Methods: `new() -> (Self, PaneId)` (first id = `PaneId(1)`, `next_id = 2`), `split(pane, axis)
  -> Option<PaneId>` (new pane placed second, ratio `0.5`), `close(pane) -> bool` (sibling
  absorbs; last pane cannot close), `swap`, `resize(pane, ratio) -> bool` (sets the ratio of the
  split **directly containing** `pane`, clamped `0.1..=0.9`), `maximize`/`restore`/`maximized`,
  `layout(bounds) -> Vec<(PaneId, PaneRect)>`. `PaneId(pub u64)`, `SplitAxis { Horizontal,
  Vertical }`, `PaneRect { x, y, width, height }` (all `f32`). **`Horizontal` places panes side
  by side; `Vertical` stacks them** - the opposite naming convention from `SplitOrientation`,
  noted below as a mapping hazard.
- `submodules/astra-widgets/src/layout/navigation.rs` - `TabBar { tabs: Vec<String>,
  active_index: usize }` (already `Serialize`/`Deserialize`). A descriptor only; not wired to the
  dock. We will **not** reuse `TabBar` for rendering (the dock tab bar carries per-tab identity,
  close actions, and selected state that `TabBar` does not model); it stays as-is.
- **Serialization gap (verified):** none of `DockLayout`, `DockPanel`, `PaneGrid`, the private
  `Node`, `PaneId`, `SplitAxis`, or `PaneRect` derive `Serialize`/`Deserialize` today. The crate
  already depends on `serde` (derive) and `serde_json` (`submodules/astra-widgets/Cargo.toml`),
  and sibling models (`SplitPane`, `TabBar`, `NavRoute`, `ViewNode`, `ViewModifier`, `ViewId`)
  already derive both. So the feature wiring is present; only the derives are missing.
- Re-exported from `submodules/astra-widgets/src/lib.rs`: `DockLayout`, `DockPanel`, `PaneGrid`,
  `PaneId`, `PaneRect`, `SplitAxis`. The `astra` prelude re-exports `astra_widgets`
  (`crates/astra/src/prelude.rs`), so new public items surface automatically.

### 0.2 P0 SplitPane - the resizable-divider machinery to REUSE (not reinvent)

- `submodules/astra-widgets/src/layout/split_pane.rs`: `SplitOrientation { Horizontal, Vertical }`
  (**`Horizontal` = side-by-side panes, left/right** - note: same word, consistent with
  `SplitAxis::Horizontal`), `DividerStyle { thickness, handle }`, `SplitSpec` (compact,
  byte-stable `encode()`/`decode()` string carried on a node `label`), and the `SplitPaneView`
  builder emitting a **three-child stack** node of kind `"SplitPane"` with children
  `[leading pane, trailing pane, "SplitDivider"]`. The `SplitDivider` child carries an
  `on_click` action id (the `on_resize_id`).
- `crates/astra/src/layout/split.rs`: pure `split_rects(parent, &SplitSpec, is_rtl) ->
  SplitRects { leading, trailing, divider, handle }`; `boundary_px` with min-extent clamping and
  RTL mirroring for `Horizontal`.
- `crates/astra/src/layout/scroll_geometry.rs`: `collect_rects` has a `"SplitPane"` branch
  (`collect_split_rects`) that **overrides** the three children's rects from the decoded
  `SplitSpec` (handle rect, not the thin divider, is written as the divider child's rect so it is
  the hit target). This is exactly the per-child rect-override mechanism the dock needs.
- `crates/astra/src/layout/split_input.rs`: the full divider interaction, all routed through
  `AstraApp::set_split_ratio(split_id, ratio)` which rewrites the node `label`, keeps the divider
  semantics `value` in sync, resyncs the retained widget tree, refreshes geometry, and only
  reports a change when the clamped ratio actually moved (zero-work invariant). Also
  `begin_split_drag`, `drag_split`, `cancel_split_drag`, `handle_split_divider_key`,
  `split_divider_accessibility`, `is_split_divider_node`.
- Capture state on `AstraApp` (`crates/astra/src/lib.rs`): `dragging_split_id: Option<u64>` and
  `split_drag_origin: Option<(f32, f32, f32)>`, initialized in `new`, cleared in `reset`, and
  exposed via `is_dragging_split()`. `events.rs` begins the drag in `PointerDown` (before the
  text-field branch), drives it in `PointerMove`, clears it in `PointerUp`, and cancels on
  `Escape`.

### 0.3 P1 accessibility / unified command path - the activation plumbing to REUSE

- `crates/astra/src/runtime/commands.rs`: `resolve_activation(id) -> Option<String>` returns the
  node's `on_click` action **only when enabled** (`node_enabled`). Pointer press (`events.rs`
  `pointer_click` → the focused-node `Enter`/`Space` branch calls `resolve_activation`), keyboard
  `Enter`/`Space`, and `AccessibilityAction::Press` (`scroll_runtime.rs
  dispatch_accessibility_action`) all converge here. **Every dock interaction that is "activate a
  command" (tab click, tab close) must carry an `on_click` action id and flow through this path.**
- P1 modifiers on `ViewModifier` (`submodules/astra-widgets/src/core/view.rs`): `role:
  Option<SemanticsRoleTag>`, `a11y_label: Option<String>`, `selected: Option<bool>`, `enabled:
  Option<bool>`, plus `key: Option<String>` (stable child identity) and `on_click`. The fluent
  `ViewExt` modifiers `.role()/.a11y_label()/.selected()/.disabled()/.key()/.on_click_id()` set
  these. `SemanticsRoleTag` (`core/semantics.rs`) is `#[non_exhaustive]` and already has `Button`,
  `List`, `ListItem`, etc.; `ListItem` is interactive/focusable.
- `crates/astra/src/layout/reconcile.rs`: `semantics_role_for_node` prefers an explicit
  `.role(..)` over the kind-derived fallback; `semantics_state_for` reflects `selected` →
  `state.checked` and `enabled == Some(false)` → `state.disabled`, and reads the ratio off a
  `"SplitDivider"` label into `state.value`. `map_role_tag` maps each `SemanticsRoleTag` to
  `astra_platform::SemanticsRole` (has `List`, `ListItem`, `Button`, `Splitter`, …).
- `crates/astra/src/runtime/hit_test.rs` `collect_targets`: a node is a focusable hit target if
  its kind is in the focusable set (`Button`, …, `SplitDivider`) **or** it declares an
  interactive role (`role_interactive`), and it is an interactive target if it has an `on_click`
  (etc.) or is focusable. So **a tab rendered as `button("Title").on_click_id(..)` is already a
  focusable, activatable, Tab-reachable hit target with no new kind needed.**

### 0.4 P2/P3/P4 test infrastructure to REUSE

- `crates/astra/src/testing/mod.rs`: `TestScene` (`render`, `render_with`, `resize`, `dispatch`,
  `click_action`, `click_label`, `settle`, `advance*`), `SceneSnapshot` (`display_list`,
  `hit_targets`, `semantics`, `focused`, `profile: FrameProfile`, `reconcile: ReconcileStats`,
  plus `get_by_label`/`get_all_by_role`/`get_by_role_and_label`). `FrameProfile` exposes
  `layouts_recomputed`, `nodes_repainted`, `nodes_reused` for zero-work assertions.
- `crates/astra/src/testing/preview.rs`: `PreviewMatrix`/`PreviewEnv`/`ThemeVariant` for
  theme/RTL/size matrices.
- `crates/astra-render-software/src/golden.rs`: `capture(..)` software pixel readback for golden
  checks (5×7 text, opaque backdrops - adequate for structure, not glyph parity).

### 0.5 Mapping hazards found during exploration (must be handled explicitly)

1. **Axis naming agrees across the two enums but reads backwards vs intuition.** Both
   `SplitAxis::Horizontal` (pane_grid) and `SplitOrientation::Horizontal` (split_pane) mean
   **side-by-side** panes. The dock view maps `SplitAxis::Horizontal → SplitOrientation::Horizontal`
   and `Vertical → Vertical` (identity). Still, the dock view does **not** build real nested
   `SplitPane` nodes; it emits its own dock-pane geometry (see §1.3), so this mapping only matters
   where we reuse `SplitSpec`/`split_rects` for a pane boundary.
2. **`PaneGrid::resize(pane, ratio)` targets the split directly containing `pane`, clamped
   `0.1..=0.9`.** A dock divider sits *between* two panes; the view must pick one of the two
   adjacent panes as the `resize` argument and convert a pixel drag to a ratio the same way
   `split_input.rs` does (`start_ratio + delta/extent`). Because the grid is a binary tree, the
   boundary between two leaves is their parent `Split`; resizing either child's "containing split"
   hits that same node, so either adjacent pane works as the argument.
3. **`PaneGrid` ratios are not exposed for reading.** `resize` is write-only; there is no getter
   for a split's current ratio, and the `Node` tree is private. The dock view needs the current
   ratio to (a) seed a divider drag's `start_ratio` and (b) encode a byte-stable label. Options
   (see §1.3 / Decision D2): expose a read path on `PaneGrid`, or treat `layout()` output as the
   source of truth and derive the ratio from adjacent pane rects. **RESOLVED: derive ratios from
   `layout()` rects** (no new `PaneGrid` getter in v1) - the model stays untouched behaviorally
   and the view already calls `layout()` every frame.
4. **`DockLayout` holds `grid` and `panels` privately with no public accessor for the grid or for
   iterating panels in order.** The view needs (a) the ordered pane→rect list (have it:
   `layout()`), and (b) each pane's `DockPanel` (have it: `panel(id)`). That is enough to render;
   no new accessor is required for rendering. Serialization needs field access (see §1.1).
5. **`DockLayout: Clone` but not `PartialEq`** (the derive is only `Debug, Clone` because
   `PaneGrid` is `PartialEq` but the map of `T` needs `T: PartialEq`; actually `BTreeMap<PaneId,
   DockPanel<T>>` is `PartialEq` when `T: PartialEq`). Adding `PartialEq` to `DockLayout<T>` is
   safe and useful for a round-trip test (`decode(encode(x)) == x`). **RESOLVED: add `PartialEq`
   to `DockLayout` and `DockPanel`.**

---

## 1. Design decisions (grounded in the above)

### 1.1 Serialization (headline requirement)

**Goal:** a `DockLayout<T>` (where `T: Serialize + DeserializeOwned`) round-trips to/from JSON,
preserving every pane, its tab list, its active tab, and the full split tree with ratios.

**Approach - derive, do not hand-author, wherever possible.** Add `#[derive(Serialize,
Deserialize)]` to:

- `PaneId` (newtype `u64`) - `submodules/astra-widgets/src/layout/pane_grid.rs`.
- `SplitAxis` - same file.
- `PaneRect` - same file (useful for debugging/snapshotting; it is a plain POD).
- `PaneGrid` and its private `Node` enum - same file. `Node` is `#[derive(Serialize,
  Deserialize)]` too; it stays private, so the serialized shape is an implementation detail of
  `PaneGrid`'s own derived representation (a nested object tree). `next_id` and `maximized`
  serialize as plain fields.
- `DockPanel<T>` - `submodules/astra-widgets/src/layout/dock.rs`. Derive with the standard serde
  bound (`T: Serialize` / `T: Deserialize<'de>`), which serde infers.
- `DockLayout<T>` - same file. `grid` and `panels` are private; `#[derive(Serialize,
  Deserialize)]` on the struct serializes private fields by field name, which is fine because the
  type is (de)serialized as a whole. The `BTreeMap<PaneId, DockPanel<T>>` serializes as a JSON
  object keyed by `PaneId`'s serialization.

**`PaneId` as a map key.** `BTreeMap<PaneId, _>` serialized to JSON requires string-like keys for
a JSON *object*. serde serializes a newtype-struct key by its inner value; a `u64` map key
serializes to a JSON string key (`"1"`) under `serde_json`. This works and round-trips. **Decision
D-SER1 (RESOLVED, ratify in review): keep `BTreeMap<PaneId, DockPanel<T>>` and rely on serde's
`u64`-key-as-string behavior.** If a reviewer prefers an explicit array-of-`{pane, panel}`
representation for schema stability, that is a drop-in `#[serde(with = ...)]` change; flagged, not
blocking. A round-trip test pins the chosen shape.

**Serialized shape (documented and pinned by the round-trip test).** Illustrative JSON for a
two-pane layout (`T = String`):

```json,ignore
{
  "grid": {
    "root": { "Split": { "axis": "Horizontal", "ratio": 0.5,
                         "a": { "Pane": 1 }, "b": { "Pane": 2 } } },
    "next_id": 3,
    "maximized": null
  },
  "panels": {
    "1": { "tabs": ["readme.md", "main.rs"], "active": "main.rs" },
    "2": { "tabs": ["Cargo.toml"], "active": "Cargo.toml" }
  }
}
```

**Round-trip test (FEAT-A).** Build a non-trivial layout (split, move, reorder, close an emptied
pane), `serde_json::to_string`, `from_str`, assert the deserialized value `==` the original
(requires `DockLayout: PartialEq`, Decision D2/§0.5.5), and assert `layout(bounds)` on both
produces identical pane→rect vectors. Also assert the active tab and tab ordering of every panel
survive, and that `next_id` is preserved so subsequent `split`s do not collide with restored ids.

**Feature wiring watch.** `astra-widgets` already enables `serde`'s `derive` feature and depends
on `serde_json` as a normal (non-dev) dependency. No `Cargo.toml` change is needed. Confirm no
`#![no_std]` or `default-features = false` strips `derive` (it does not; the manifest is plain).

### 1.2 The dock `View` - `DockView<T>` builder lowering to the retained tree

**Decision D1 (RESOLVED, ratify in review): add a new `DockView<T>` builder** rather than
implementing `View` on `DockLayout<T>` directly. Reasons: (a) `View::into_node(self, ..)` consumes
`self`, but a dock is long-lived state the caller keeps across frames - it must be *borrowed*, not
moved, each frame; (b) rendering needs a caller closure to build each tab's content and a label
source for each tab, which are not part of the serializable model and must not pollute it; (c) this
mirrors P0, where the serializable `SplitPane` model is separate from the `SplitPaneView` builder.

**Constructor + builder shape (RESOLVED, ratify in review).** Consistent with P0's SwiftUI-ish
direction (children/config via a builder, free-function entry point):

```rust,ignore
// submodules/astra-widgets/src/layout/dock/view.rs (new; see §2)
// `tabs` closures and `content` closure are the non-serializable rendering inputs.

pub fn dock<T, F, V>(layout: &DockLayout<T>, content: F) -> DockView<'_, T, F>
where
    T: Clone + PartialEq + Serialize,       // model bound; see below
    F: Fn(&T) -> V,                         // builds the active tab's body
    V: View;

impl<'a, T, F, V> DockView<'a, T, F>
where T: Clone + PartialEq + Serialize, F: Fn(&T) -> V, V: View {
    /// Bounds the dock lays its panes into (defaults to fill; see D3).
    #[must_use] pub fn size(self, w: f32, h: f32) -> Self;
    /// Maps a tab value to its display/title string. Defaults to `ToString`/`Display` if `T: Display`
    /// via a separate `dock_titled` entry point; the base `dock(..)` requires `.titles(..)`.
    #[must_use] pub fn titles(self, f: impl Fn(&T) -> String + 'a) -> Self;
    /// Divider appearance/hit sizing shared by every pane boundary. Defaults to `DividerStyle::default()`.
    #[must_use] pub fn divider(self, style: DividerStyle) -> Self;
    /// Action-id prefix used to build per-tab activate/close/resize/drag action strings (see §1.4).
    /// Defaults to `"dock"`. A caller with two docks sets distinct prefixes.
    #[must_use] pub fn command_prefix(self, prefix: impl Into<String>) -> Self;
    /// Tab bar height in logical px. Defaults to 28.0.
    #[must_use] pub fn tab_bar_height(self, px: f32) -> Self;
}
```

**Model bound (RESOLVED, ratify in review):** `T: Clone + PartialEq` is required by the model
already; the view additionally needs **a title source** (`.titles(..)` closure, or `T: Display`
via a `dock_titled` convenience) and **a stable key per tab**. The key is derived from the title
by default; if two tabs can share a title, the caller supplies `.keys(..)`. **`T: Serialize` is
NOT required to render** - it is only needed to serialize the layout. To keep the rendering path
usable with non-serializable `T`, the `Serialize` bound lives on the *serialization* API
(`DockLayout::to_json`, or just `serde_json::to_string(&dock)`), not on `DockView`. **Decision
D-BOUND (RESOLVED): `DockView` requires `T: Clone + PartialEq` only; serialization requires
`T: Serialize`/`DeserializeOwned` at the call site that serializes.**

**Emitted node structure.** `DockView::into_node` (it still implements `View` so it can sit in a
`col!`/`row!`; it captures a cloned snapshot of what it needs from the borrowed `&DockLayout`
during construction) produces one container node of a **new kind `"Dock"`**:

- The `"Dock"` node's `label` carries a compact, byte-stable `DockSpec` string: the list of
  `(PaneId, PaneRect)` from `layout()` plus the divider style and command prefix. This mirrors how
  `SplitSpec`/`LazyMeta` ride on a `label`, and lets `astra` position the panes without
  re-deriving the grid tree.
- Children: **one `"DockPane"` child per pane** (keyed by `PaneId` via `.key(pane_id)` so
  reconcile keeps identity across frames), each a stack of exactly two children:
  1. a **`"DockTabBar"`** node (kind reused for layout as a horizontal stack) whose children are
     one **tab item per tab**: each tab item is itself a small stack of a `button(title)` (role
     `ListItem`, `.selected(is_active)`, `on_click_id = activate action`, `.key(tab_key)`) and a
     **close affordance** `button("×")` (role `Button`, `on_click_id = close action`). The active
     tab carries `.selected(true)`. The tab item also carries `on_drag`/drag metadata for tab
     dragging (§1.5).
  2. the **active tab's content**, built by `content(&active_tab_value)`; an empty pane (possible
     only transiently) renders an empty placeholder.
- **Divider children:** between sibling panes the grid tree has split boundaries. Rather than
  reconstruct the tree in the node graph, the `"Dock"` node additionally emits **one
  `"SplitDivider"` child per internal boundary** (kind reused verbatim from P0), each `.key`ed by
  a stable boundary id and carrying the P0 divider `label` (`"H:thickness:ratio"` /
  `"V:thickness:ratio"`) plus an `on_click` resize action id. `astra` positions each divider from
  the `DockSpec` geometry (the boundary between two pane rects). This reuses the P0 `"SplitDivider"`
  paint, hit-test (focusable), semantics (`Splitter` role + ratio value), and keyboard/a11y step
  code **without** adding a new divider kind. See §1.3 for how boundaries are enumerated.

So the `"Dock"` node is `[DockPane*, SplitDivider*]`, with panes positioned by the model's rects
and dividers overlaid on boundaries - structurally analogous to P0's
`[leading, trailing, SplitDivider]`, generalized to N panes.

### 1.3 Geometry, boundaries, and ratios (owned by `astra`)

- **Pane rects:** the `DockSpec` label carries the exact `Vec<(PaneId, PaneRect)>` from
  `DockLayout::layout(bounds)`, computed by the builder from its configured `size` (or the parent
  rect at layout time - see Decision D3). `astra` reads these in a new `"Dock"` branch of
  `collect_rects` (`scroll_geometry.rs`) and overrides each `"DockPane"` child's rect, exactly as
  `collect_split_rects` overrides the three split children. Within a pane, the tab bar takes the
  top `tab_bar_height` px and the content takes the remainder (a simple vertical split of the pane
  rect, computed in `astra`, not via a nested flex, to keep placement deterministic and zero-work).
- **Boundaries and ratios (the §0.5.2/§0.5.3 hazards):** the dock does not expose the grid tree,
  and ratios are not readable. **Resolution (Decision D2, RESOLVED):** enumerate internal
  boundaries geometrically from the pane rect list. Two panes are adjacent across a vertical
  boundary when they share an x edge and overlap in y (and symmetrically for horizontal). For each
  such boundary the view assigns a **stable boundary key** derived from the sorted pair of
  `PaneId`s on either side (`"b:{lo}:{hi}"`), emits a `"SplitDivider"` there, and encodes the
  current ratio as `shared_extent_before / total_extent` read straight from the two pane rects. A
  divider drag converts a pixel delta to a new ratio (`start_ratio + delta/extent`, mirrored for
  RTL horizontal, identical to `split_input.rs drag_split`) and calls back into the model via
  `PaneGrid::resize(one_adjacent_pane, new_ratio)` (see §1.4). Because `resize` targets the split
  *containing* the pane, and the boundary between two leaves is their common parent split, passing
  either adjacent pane resizes that boundary.
  - **Limitation to document:** deriving a boundary purely from shared edges is unambiguous for the
    binary-tree layouts `PaneGrid` produces (every internal node splits one rect into two along one
    axis, so each boundary separates exactly two rect groups). The boundary key uses the two
    *nearest* pane ids across the edge; for a boundary that separates a leaf from a subtree, any
    leaf pane on each side that is directly adjacent works because `resize` resolves to the same
    containing split. A nested-dock test (§4) pins that inner and outer boundaries get distinct
    keys and independent drags (no cross-talk).
- **Byte-stable label:** `DockSpec::encode` formats pane rects and ratios with fixed precision
  (`{:.2}` for px, `{:.4}` for ratios, like `SplitSpec`) so an unchanged frame serializes
  identically and diffs equal (zero-work, §1.6). Divider labels reuse P0's exact format.

**Decision D3 (RESOLVED, ratify in review): `DockView::size(w, h)` is required in v1** (no
"fill parent" auto-size), because the model's `layout()` needs concrete bounds and the builder
computes rects at `into_node` time. A later enhancement could defer rect computation to the
`astra` layout pass (reading the parent rect) and recompute in `collect_rects`; flagged as a
follow-up, not v1, to keep the geometry path identical to how the builder encodes it.

### 1.4 Interaction, every path through existing plumbing (no product policy in core)

All command activations carry an `on_click` action id so they flow through
`resolve_activation` (P1). Action ids are built from `command_prefix` and the tab key so the
*caller* interprets them; the dock never mutates its own model on click. **The caller owns the
`DockLayout` and applies the model mutation when it receives the action** (the harness/test does
this explicitly; a real app does it in its update function). This matches P0, where
`on_resize_id` is returned to the caller and the caller decides what to persist - and matches the
brief's "no product policy hardcoded".

- **Tab activate:** tab item `button` has `on_click_id = "{prefix}:activate:{pane}:{tab_key}"`.
  Pointer press, `Enter`/`Space`, and `AccessibilityAction::Press` all resolve it via
  `resolve_activation`. The caller maps the action to `dock.activate(&tab)` and re-renders.
- **Tab close:** close `button` has `on_click_id = "{prefix}:close:{pane}:{tab_key}"`. Caller maps
  to `dock.close_tab(&tab)` (which closes an emptied non-last pane per the model). Re-render.
- **Divider resize:** each `"SplitDivider"` carries `on_click = "{prefix}:resize:{boundary_key}"`
  and reuses the **entire** P0 divider machinery - `begin_split_drag`, `drag_split`,
  `set_split_ratio`, keyboard arrows/Home/End, `Escape` cancel, `Increment`/`Decrement` a11y.
  The only new seam: a dock divider's "split node" is the `"Dock"` node (not a `"SplitPane"`
  node), and its ratio must round-trip into `PaneGrid::resize`. **Decision D-RESIZE (RESOLVED):**
  generalize the P0 helpers to recognize a `"SplitDivider"` owned by a `"Dock"` parent: the
  resize writes the new ratio into that divider's `label` (so paint/semantics/geometry update
  live, zero remount) and returns the `on_click` resize action to the caller; the caller calls
  `PaneGrid::resize` via `DockLayout` and re-renders, at which point `DockSpec` reflects the new
  rects. This keeps the model authoritative while the live drag stays smooth. The generalization is
  a small change to `split_owner_of_divider`/`split_spec` to also resolve a `"Dock"`-owned divider
  (its geometry comes from `DockSpec`, its ratio from the divider label).
- **Draggable tabs (§1.5):** a new pointer-drag capture, modeled on `dragging_split_id`.

### 1.5 Draggable tabs: capture + drop-target model

**New capture state on `AstraApp` (mirrors `dragging_split_id`):**

```rust,ignore
// crates/astra/src/lib.rs
dragging_tab: Option<DragTab>,   // None when idle
// where DragTab { tab_node_id: u64, origin: (f32, f32), source_pane: u64, tab_key: String }
```

Initialized in `new`, cleared in `reset`, **and cleared on unmount** in the same removal-cleanup
path that clears `dragging_text_id`/`dragging_split_id` (§0.2, §1.6). Expose
`is_dragging_tab()` for the lifecycle test, matching `is_dragging_split()`.

- **Begin:** in `PointerDown`, after the split-drag check, if the hit target is a tab item (kind
  `"DockTab"` or a node carrying a `tab_key` in an encoded label / a dedicated modifier - see
  Decision D-TABID), capture `dragging_tab`. A plain click that releases without moving past a
  small threshold is still a click (activation), so the tab-drag capture only *suppresses*
  activation once the pointer moves beyond a few px (store origin; compare in `PointerMove`).
- **Drag / drop targets:** on `PointerMove` with `dragging_tab` set, hit-test the pointer against
  the dock's pane rects (from `DockSpec`) and compute a **drop intent**, exposed as primitives (no
  snap/magnetic policy in core):
  - over a tab bar, between two tab items → **reorder/insert index** within that pane;
  - over a pane's center → **move to that pane** (append);
  - over a pane's **edge band** (configurable fraction of the pane, default outer 25%) →
    **split-out on that edge** (edge dock), mapping the edge to a `SplitAxis`
    (left/right → `Horizontal`, top/bottom → `Vertical`).
- **Commit on `PointerUp`:** the dock returns a **drag-drop action** to the caller encoding the
  resolved intent: `"{prefix}:movetab:{src_pane}:{tab_key}->{dst_pane}#{index}"` for reorder/move,
  or `"{prefix}:splittab:{src_pane}:{tab_key}@{edge}"` for an edge dock. The caller maps these to
  `dock.move_tab(&tab, dst, index)` / `dock.split_with_tab(&tab, axis)` and re-renders. The core
  never mutates the model; it only reports the resolved primitive (brief: "expose the primitives").
- **Keyboard/a11y equivalents (reasonable subset, RESOLVED):** a focused tab supports
  `Ctrl+Shift+Arrow` to move the tab to the adjacent pane in that direction (reorder within pane
  with `Ctrl+Arrow`), emitting the same `movetab`/`splittab` actions, and exposes the move as an
  `AccessibilityAction::Press` on a per-tab "move" affordance is **out of scope for v1**
  (flagged). Rationale: full keyboard docking is a large surface; v1 ships reorder + move-to-
  adjacent-pane via keyboard and leaves edge-dock-by-keyboard to P5.1.

**Decision D-TABID (RESOLVED, ratify in review):** tab items are kind **`"DockTab"`** with the
tab key carried in `modifiers.key` and the pane id + key encoded in the `on_click` action; a new
kind (not a bare `Button`) lets `begin_tab_drag` and the drop-target code identify tabs
unambiguously without string-parsing every button. `"DockTab"` is added to the focusable kind set
in `hit_test.rs` and mapped to `SemanticsRole::ListItem` in `semantics_role_for`, and it reuses the
`Button` paint path for its label + close glyph.

### 1.6 Zero-work and cleanup invariants

- **Unchanged dock = zero work.** `DockSpec`/divider labels are fixed-precision and deterministic,
  so a repeated identical frame diffs equal in `diff_same_topology`/`node_patch`: `layouts_recomputed
  == 0`, `nodes_repainted == 0`. Keyed `"DockPane"`/`"DockTab"` children keep identity across
  frames so reorder/move is a keyed structural edit, not a full remount (reusing the keyed-identity
  machinery `LazyColumn` relies on). A dedicated test (`repeat_frame_zero_work`) asserts the encoded
  `DockSpec` string is byte-identical across two identical frames.
- **Dirtying is scoped.** A divider drag rewrites only that divider's `label` + the two adjacent
  pane rects (and their subtrees' bounds), marks only those paint-dirty, and never remounts -   identical to `set_split_ratio`/`refresh_split_geometry`. A tab activate/close/move dirties only
  the affected pane subtree after the caller re-renders (keyed reconcile patches, not remount).
- **Capture cleared on unmount.** `dragging_tab` (and the existing `dragging_split_id`) are cleared
  when the owning node is removed during reconcile and in `reset()`. Tests
  `unmount_clears_dragging_tab` and `unmount_clears_dragging_split_id` (dock variant) pin this.

---

## 2. File-by-file change map (≤500 lines/file; folder grouping per AGENTS.md)

`dock.rs` is ~160 lines (model only). The view, spec, geometry, and interaction code must not be
piled into it. **Create a `dock/` module folder** in `astra-widgets` and dedicated files in
`astra`, keeping every file well under 500 lines.

### 2.1 `submodules/astra-platform`
- **No change required.** `SemanticsRole` already has `List`, `ListItem`, `Button`, `Splitter`.
  Tabs map to `ListItem`, the tab strip to `List`, close buttons to `Button`, dividers to
  `Splitter`. `AccessibilityAction` already has `Press`, `Focus`, `Increment`, `Decrement` -   enough for tab activate/close and divider resize. **Decision D-PLAT (RESOLVED): no new
  `SemanticsRole` or `AccessibilityAction` in v1.** (A dedicated `Tab`/`TabList` role could be
  added later for richer AT; flagged as P5.1, not needed to be correct now.)

### 2.2 `submodules/astra-widgets`
- `src/layout/dock.rs` (model): add `#[derive(Serialize, Deserialize)]` and `PartialEq` to
  `DockLayout<T>` and `DockPanel<T>`; keep all existing methods and the existing test unchanged.
  Convert the module into a folder if it would exceed 500 lines after adding a small
  `to_json`/`from_json` convenience (optional) - **RESOLVED: keep `dock.rs` as the model file**,
  add only derives + `PartialEq`; put the view in a new file.
- **New** `src/layout/dock/` folder - but note `dock.rs` already exists as a flat file. **Move
  `dock.rs` → `dock/model.rs`** and add `dock/view.rs`, `dock/spec.rs`, with `dock/mod.rs`
  re-exporting `DockLayout`, `DockPanel`, `DockView`, `dock`, `dock_titled`, `DockSpec`. Update
  `layout/mod.rs` (`pub mod dock;` already present → now points at the folder) and `lib.rs`
  re-exports (`pub use dock::{DockLayout, DockPanel};` → add `DockView, dock, dock_titled`). Keep
  the crate-root re-export names stable (AGENTS.md).
  - `dock/model.rs`: the current model + derives (≈180 lines).
  - `dock/spec.rs`: `DockSpec` encode/decode (pane rects, ratios, divider style, command prefix,
    tab-bar height) - compact, byte-stable, dependency-free string, mirroring `SplitSpec`.
  - `dock/view.rs`: `DockView<'a, T, F>`, the `dock`/`dock_titled` constructors, builder
    modifiers, and `impl View` emitting the `"Dock"` / `"DockPane"` / `"DockTabBar"` / `"DockTab"`
    / `"SplitDivider"` node graph. Reuses `DividerStyle` from `split_pane`.
- `src/layout/pane_grid.rs`: add `#[derive(Serialize, Deserialize)]` to `PaneId`, `SplitAxis`,
  `PaneRect`, `PaneGrid`, and the private `Node`. No behavioral change.
- `src/lib.rs`: extend re-exports as above.

### 2.3 `submodules/astra-style-layout`
- **No new API required.** `"Dock"`, `"DockPane"`, `"DockTabBar"` lower to the existing `stack`
  layout; `"DockTab"` to a leaf/stack; `astra` overrides concrete rects in the geometry pass
  (same approach P0 uses for `SplitPane`). Document this so a reviewer does not expect a new flex
  mode.

### 2.4 `crates/astra`
- **New** `src/layout/dock_geometry.rs`: pure helpers - tab-bar vs content split of a pane rect,
  boundary enumeration from the pane rect list (§1.3), ratio-from-rects, and pointer→drop-intent
  classification (reorder index / move / edge-dock). Unit-tested in-file. (Kept separate from
  `split.rs` to respect file size and concern separation.)
- **New** `src/layout/dock_input.rs`: `AstraApp` tab-drag capture + drop resolution
  (`begin_tab_drag`, `drag_tab`, `commit_tab_drag`, `cancel_tab_drag`) and the dock-divider resize
  bridge that reuses `set_split_ratio`-style logic for a `"Dock"`-owned `"SplitDivider"`. Mirrors
  `split_input.rs`. Clears `dragging_tab` on unmount.
- `src/layout/scroll_geometry.rs`: add a `"Dock"` branch to `collect_rects` that overrides each
  `"DockPane"` child rect from the decoded `DockSpec`, splits each pane into tab-bar + content, and
  places each `"SplitDivider"` on its boundary (handle rect as the hit target). Mirrors
  `collect_split_rects`. If this pushes the file over budget, extract the dock branch into
  `dock_geometry.rs` and call it (preferred).
- `src/layout/reconcile.rs`: `build_layout` adds `"Dock" | "DockPane" | "DockTabBar" =>
  LayoutNode::stack`, `"DockTab" => stack`; `semantics_role_for` maps `"DockTabBar" => List`,
  `"DockTab" => ListItem` (and `"SplitDivider" => Splitter` already exists). `semantics_state_for`
  already reflects `.selected()` → `checked` for the active tab.
- `src/runtime/hit_test.rs`: add `"DockTab"` (and, if used as a focusable strip, not `"DockTabBar"`)
  to the focusable kind set so tabs are Tab-reachable; `"SplitDivider"` is already covered.
- `src/paint/painter.rs`: route `"DockTab"` into the existing button/label paint branch (label +
  selected background + close glyph); `"DockPane"`/`"DockTabBar"`/`"Dock"` are plain containers
  (background/border via modifiers). `"SplitDivider"` paint is unchanged.
- `src/runtime/events.rs`: in `PointerDown`, add the tab-drag begin after the split-drag begin;
  in `PointerMove`, drive `drag_tab` when `dragging_tab` is set (before text-drag); in `PointerUp`,
  `commit_tab_drag` and return its action; `Escape` cancels an in-progress tab drag (alongside the
  existing split-drag cancel). Add the `Ctrl+Arrow`/`Ctrl+Shift+Arrow` tab-move keys for a focused
  `"DockTab"` (guarded by focused kind), emitting the `movetab` action.
- `src/lib.rs`: add `dragging_tab` field + a `DragTab` struct (or keep `DragTab` in
  `dock_input.rs`), init in `new`, clear in `reset`, clear on unmount; add `is_dragging_tab()`.
  Keep drag helpers out of `lib.rs` (file is ~437 lines) - put them in `dock_input.rs`.
- `src/prelude.rs`: ensure `dock`, `dock_titled`, `DockView`, `DockLayout`, `DockPanel`, `PaneId`,
  `SplitAxis`, `PaneRect`, `DividerStyle` are reachable (the `astra_widgets` glob re-export already
  covers the model + `DividerStyle`; add the new view names if the glob does not cover them).

### 2.5 Examples / docs
- `crates/astra-ide-demo`: add a dock usage (the IDE demo is the natural home - a file tree pane,
  an editor pane, a terminal pane). **Decision D-EX (RESOLVED): extend `astra-ide-demo`** rather
  than `settings_panel`, because the IDE is the brief's motivating "payoff" app and already has the
  panels; keep the change scoped (one dock wrapping existing panels, wired to a persisted layout).
  Do not change the `counter` example (the gate runs `cargo run -p astra --example counter`).
- `docs/COOKBOOK.md`: a new recipe "Serializable dock layout" - build a dock, render it, serialize
  to JSON, restore it, and build panes via the `content` closure. Compiled as a doctest wired
  through `astra-app` (`docs/COOKBOOK.md` is `include_str!`'d in `crates/astra-app/src/lib.rs`).
  Windowless `TestScene`/`View` construction compiles as plain `rust`; anything needing a window is
  `rust,no_run` or `rust,ignore` with a one-line reason.

---

## 3. Red→green task breakdown (each stage independently shippable; each ends with the full gate)

Follows the `FRAMEWORK_IMPROVEMENTS.md`/splitpane.md batch style: failing test first, then the
implementation, then the four-command gate.

**FEAT-A - Environment baseline + serialization.**
- Confirm the pinned-toolchain gate is green before any change (record baseline).
- Red: `submodules/astra-widgets/tests/` (or an in-`dock/model.rs` test) `dock_round_trips_json`:
  build a non-trivial `DockLayout<String>`, `to_string`→`from_str`, assert `==` and that
  `layout(bounds)` matches on both; assert active tab/order/`next_id` preserved.
- Green: add `Serialize`/`Deserialize` derives to `PaneId`, `SplitAxis`, `PaneRect`, `PaneGrid`,
  `Node`, `DockPanel`, `DockLayout`; add `PartialEq` to `DockLayout`/`DockPanel`. Move `dock.rs`
  → `dock/model.rs`; add `dock/mod.rs`. No view yet.
- Independently shippable: serialization is useful on its own.

**FEAT-B - Static render of panes + tabs (no interaction).**
- Red: `crates/astra/tests/dock_controls.rs` (a file of this name already exists - extend it, or
  add `dock_layout.rs`) `dock_renders_pane_per_leaf_with_tabbar`: a two-pane dock renders two
  `"DockPane"`s; each has a `"DockTabBar"` with one `"DockTab"` per tab; the active tab's semantics
  node is `checked`/selected; pane rects match `DockLayout::layout`; tab-bar + content split the
  pane; `retained_matches_fresh` (reconcile == fresh mount geometry).
- Green: `DockSpec` (spec.rs), `DockView` (view.rs) emitting the node graph; `build_layout`/
  `semantics_role_for` kinds; `collect_rects` `"Dock"` branch / `dock_geometry.rs`; `painter.rs`
  `"DockTab"`; `hit_test.rs` focusable `"DockTab"`.

**FEAT-C - Tab activate + close via the unified command path.**
- Red: clicking a tab emits `{prefix}:activate:..` and (after the caller applies `activate`) the
  clicked tab becomes `selected`; clicking close emits `{prefix}:close:..` and (after `close_tab`)
  the tab is gone and an emptied non-last pane closes (`panel_count` drops). `Enter`/`Space` and
  `AccessibilityAction::Press` resolve the same actions. Disabled tab is inert on all three paths.
- Green: wire tab/close `on_click` ids through `resolve_activation` (no new resolver - reuse P1).

**FEAT-D - Divider resize via P0 split-drag reuse.**
- Red: dragging a boundary divider changes the two adjacent pane ratios and re-lays out; the drag
  emits `{prefix}:resize:{boundary}` only when the clamped ratio changed; `Escape` cancels and
  restores; `ArrowLeft/Right`/`ArrowUp/Down`/`Home`/`End` and `Increment`/`Decrement` step it;
  divider semantics expose `Splitter` + ratio value; RTL horizontal mirrors movement.
- Green: `dock_input.rs` resize bridge + generalize `split_owner_of_divider`/`split_spec`/
  `set_split_ratio` to accept a `"Dock"`-owned `"SplitDivider"`; `events.rs` already routes
  divider pointer/keys through the P0 path (reused).

**FEAT-E - Draggable tabs: reorder, move across panes, split-out on edge drop.**
- Red: drag a tab within its bar → `movetab` with a new index (reorder); drag onto another pane's
  center → `movetab` to that pane; drag onto a pane edge band → `splittab` with the mapped axis;
  a sub-threshold press-release is still an activate (not a drag); `Escape` mid-drag cancels;
  `unmount_clears_dragging_tab`. Keyboard `Ctrl+Arrow` reorders / `Ctrl+Shift+Arrow` moves to the
  adjacent pane.
- Green: `dragging_tab` capture + `dock_input.rs` (`begin/drag/commit/cancel_tab_drag`),
  pointer→drop-intent classifier in `dock_geometry.rs`, `events.rs` wiring, unmount/reset cleanup,
  `is_dragging_tab()`.

**FEAT-F - Nested splits + example + cookbook.**
- Red: `nested_dock_isolated` (§4, required): a horizontal split whose one side is itself split
  vertically renders independent dividers with no cross-talk; dragging the inner divider leaves the
  outer boundary's rects/hit target unchanged and vice versa; `repeat_frame_zero_work`.
- Green: confirm boundary enumeration handles the nested tree; extend `astra-ide-demo` with a dock;
  add the COOKBOOK recipe. Run the full gate incl. `RUSTDOCFLAGS="-D warnings" cargo doc`.

FEAT-A…F are sequential (each builds on the previous). Within a FEAT the individual tests are
independent and may be written in any order. **Deferral note:** if FEAT-E's edge-dock drop or the
keyboard docking subset proves too large to land cleanly in one batch, split it into **P5.1
(tab dragging / edge docks)** and ship A–D + static nesting first; A–D alone already deliver a
serializable, rendered, resizable dock, which is independently valuable.

---

## 4. Tests to add/extend (headless `TestScene`; P3 preview + P4 golden where useful)

New/extended file(s) under `crates/astra/tests/` (reuse the existing `dock_controls.rs` name or add
`dock_layout.rs`) plus the model round-trip in `astra-widgets`:

- `dock_round_trips_json` (FEAT-A, astra-widgets): serde JSON round-trip preserves panes, tab
  lists, active tab, split tree + ratios, and `next_id`; `decode(encode(x)) == x`;
  `layout(bounds)` identical before/after.
- `dock_renders_pane_per_leaf_with_tabbar` (FEAT-B): one `"DockPane"` per leaf; one `"DockTab"`
  per tab; active tab `selected`/`checked`; a close affordance per tab; pane rects == model
  `layout()`; tab bar + content partition the pane; divider overlay consumes no pane space.
- `retained_matches_fresh` (FEAT-B): after a reconcile edit, `"DockPane"`/`"DockTab"` hit rects ==
  a fresh mount of the same layout (the `FRAMEWORK_LESSONS` retained==fresh invariant).
- `tab_click_activates` / `tab_close_removes_and_closes_empty_pane` (FEAT-C): pointer, `Enter`/
  `Space`, and `AccessibilityAction::Press` all route through `resolve_activation`; closing the
  last tab of a non-last pane drops `panel_count`; disabled tab inert on all three paths.
- `divider_drag_changes_ratio_and_relayouts`, `divider_drag_clamps`,
  `escape_cancels_divider_drag`, `keyboard_resize_steps`, `rtl_divider_mirrors`,
  `divider_accessibility_increment_decrement` (FEAT-D): reuse the P0 split tests' shape against a
  dock boundary; assert `resize` action emitted only on a changed clamped ratio.
- `tab_drag_reorders_within_pane`, `tab_drag_moves_across_panes`, `tab_drag_edge_splits_out`,
  `subthreshold_press_is_activate_not_drag`, `escape_cancels_tab_drag`,
  `keyboard_moves_tab_to_adjacent_pane` (FEAT-E): assert the correct `movetab`/`splittab` action
  (index, dst pane, axis) is returned; the harness applies the model mutation and asserts the new
  tree.
- `nested_dock_isolated` (FEAT-F, **required**): horizontal split with a nested vertical split;
  (a) inner and outer dividers are distinct hit targets mapping to distinct boundary keys;
  (b) inner drag changes only inner pane rects; (c) outer drag changes only outer pane rects;
  (d) no cross-talk between the two drags.
- `repeat_frame_zero_work` (FEAT-F): second identical frame recomputes 0 layouts, repaints 0
  nodes; the encoded `DockSpec` + divider labels are byte-identical across the two frames.
- `unmount_clears_dragging_tab` and `unmount_clears_dragging_split_id` (dock variant): begin a
  drag, reconcile to a tree without the dock, assert capture fields cleared.
- **P3 preview:** a `PreviewMatrix` over dark/light + LTR/RTL + two sizes renders a two-pane dock
  without panics and with the active tab selected in every cell (structural, deterministic).
- **P4 golden (software `capture`):** one golden of a two-pane dock asserting stable structure
  (tab-bar strip, divider position); documented as structure-only (5×7 text, not glyph parity),
  recorded skippable where GPU parity would be needed.

In-file unit tests: `dock_geometry.rs` (tab-bar/content split, boundary enumeration, ratio-from-
rects, drop-intent classification incl. edge bands and RTL); `dock/spec.rs` (`DockSpec` encode/
decode round-trip + byte stability).

---

## 5. Verification gate (must pass on Linux; pinned toolchain, writable dirs)

```sh
export PATH="$HOME/.cargo/bin:$PATH" \
  RUSTUP_TOOLCHAIN=1.92.0-x86_64-unknown-linux-gnu \
  CARGO_HOME=/tmp/cargo-home \
  CARGO_TARGET_DIR=/tmp/astra-target
cargo test --workspace --locked \
  && cargo run -p astra --example counter --locked \
  && cargo clippy --all-targets --locked -- -D warnings \
  && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked
```

`Cargo.lock` is committed; keep `--locked`. No snapshot/generated files are involved. Use
`rg`/shell grep for searching (indexed search may lag). Every FEAT ends by running all four
commands. `clippy` runs with `cognitive_complexity = "deny"` (workspace lint) - keep the new drag
and geometry functions small and single-purpose.

---

## 6. COOKBOOK recipe (compiled doctest)

Add a numbered recipe "Serializable dock layout" to `docs/COOKBOOK.md`, matching existing style.
Because every `rust` block in `docs/*.md` compiles as a doctest wired into `astra-app`:

- Use `use astra::prelude::*;` and blessed builders.
- Show: `let (mut dock, root) = DockLayout::new(vec!["readme.md".to_string(), "main.rs".into()]);`
  then `dock.split_with_tab(&"main.rs".to_string(), SplitAxis::Horizontal);`, render with
  `dock(&dock, |tab| txt!(tab)).titles(|t| t.clone()).size(w, h)`, then
  `let json = serde_json::to_string(&dock)?; let restored: DockLayout<String> =
  serde_json::from_str(&json)?;` and assert `restored == dock`.
- Describe (in prose, not asserted in the doctest) that tab click/close/divider-resize/tab-drag
  emit caller actions (`{prefix}:activate/close/resize/movetab/splittab:..`) which the app maps to
  `dock.activate/close_tab/resize/move_tab/split_with_tab` - keeping product policy in the app.
- Mark plain `rust` if windowless (constructs a `DockLayout`/`View`/`TestScene` only); use
  `rust,no_run` if it needs `run_app`/a window, or `rust,ignore` with a one-line reason.

---

## 7. Risks, open questions, and maintainer sign-off

Each item has a recommended default already applied; **ratify in review**. Nothing here is
irreversible except the public-API names and the serialized JSON shape, both flagged.

1. **Serialized shape (D-SER1) - RESOLVED default, ratify:** keep `BTreeMap<PaneId, DockPanel>`
   and rely on serde's `u64`-key-as-JSON-string behavior; the `Node` tree serializes as nested
   objects. If the maintainer wants a schema-stable array-of-`{pane, panel}` or a flattened split
   descriptor, it is a `#[serde(with=..)]` swap; the round-trip test pins whatever ships. **This
   is the one genuinely hard-to-change surface (persisted files depend on it).** Recommend adding a
   `version` field to the serialized `DockLayout` now to allow future migration - **flagged as a
   cheap insurance decision for the maintainer.**
2. **Public API names (D1/D-BOUND/D3) - RESOLVED defaults, ratify:** `dock(&layout, content)` +
   `dock_titled`, builder `DockView`, `.titles/.size/.divider/.command_prefix/.tab_bar_height`.
   `DockView` requires only `T: Clone + PartialEq`; `Serialize` lives on the serialize call site.
   `size(w,h)` required in v1 (no fill-parent). All changeable in review with no behavior impact.
3. **Not building real nested `SplitPane` nodes (D-RESIZE/D2) - RESOLVED default, ratify:** the
   dock emits its own `"Dock"` + `"DockPane"` + boundary `"SplitDivider"` graph and derives ratios
   from `layout()` rects rather than reading the private `PaneGrid` tree, then writes resize back
   via `PaneGrid::resize`. Alternative (reconstruct a `SplitPane` tree from the grid) was rejected
   as more code and a second geometry source of truth. If the maintainer prefers exposing a
   read-only ratio/tree accessor on `PaneGrid` instead of rect-derivation, that is a small additive
   change; flagged.
4. **`SemanticsRole`/`AccessibilityAction` (D-PLAT) - RESOLVED default:** reuse `List`/`ListItem`/
   `Button`/`Splitter` and `Press`/`Increment`/`Decrement`; add nothing to `astra-platform` in v1.
   A dedicated `Tab`/`TabList` role for richer AT is **deferred to P5.1** (flagged, non-blocking).
5. **Drag-capture generalization:** we add `dragging_tab` beside `dragging_split_id`/
   `dragging_text_id` rather than unifying them into one capture enum (YAGNI; a future refactor
   could unify). The new capture **must** be cleared on unmount and in `reset()` (tested).
6. **Edge-dock + keyboard docking surface size - flagged for possible P5.1 split:** draggable tabs
   with edge docks (FEAT-E) is the largest, least-mechanical part. If it cannot land cleanly in one
   batch, ship FEAT-A…D + static nesting as P5 and move tab-dragging/edge-docks to **P5.1**; A–D
   already give a serializable, rendered, resizable, nested dock. Keyboard edge-dock is already
   deferred to P5.1 (§1.5); v1 keyboard covers reorder + move-to-adjacent-pane only.
7. **Boundary enumeration from rects (§1.3):** robust for the binary-tree layouts `PaneGrid`
   produces (each internal node bisects one rect along one axis). Documented limitation: it assumes
   axis-aligned, non-overlapping panes (always true from `PaneGrid::layout`). The nested test pins
   isolation; if a future non-tree layout appears, revisit.
8. **Label precision / zero-work:** `DockSpec` uses `{:.2}` px / `{:.4}` ratio and divider labels
   reuse P0's format, validated byte-identical by `repeat_frame_zero_work`.
9. **File-size discipline:** `dock.rs`, `lib.rs`, and `scroll_geometry.rs` are near or will exceed
   limits; the plan moves the model into `dock/model.rs`, keeps drag/geometry in new `astra` files
   (`dock_input.rs`, `dock_geometry.rs`), and keeps drag helpers out of `lib.rs`.
