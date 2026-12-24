# P1: Unified accessible command state

Planning document. No library code is written here. This plan routes pointer
activation, `Enter`/`Space`, and `AccessibilityAction::Press` through one
enabled-aware path, and lets a clickable container declare an explicit role,
label, and state so `semantics_role_for` stops defaulting custom controls to
`SemanticsRole::Group`.

Grounded in the current `main` (SplitPane P0 merged). File and line references
are to the tree as read during planning.

---

## 1. Goal and scope

Today three activation paths resolve independently:

- Pointer: `HitTestTree::dispatch_click` returns `target.action`, surfaced by
  `AstraApp::dispatch_event` for `UiEvent::PointerDown` / `PointerMultiClick`
  (`crates/astra/src/runtime/events.rs`).
- Keyboard: `dispatch_key_down` resolves `Enter`/`Space` by reading
  `hit_targets.target_by_id(fid).action` (`events.rs`, the `else if` arm around
  the `Enter`/`Space` check).
- Accessibility: `dispatch_accessibility_action(id, AccessibilityAction::Press)`
  reads `node.modifiers.on_click` directly (`crates/astra/src/layout/scroll_runtime.rs`).

None of them consult any enabled/disabled flag, because no such flag reaches the
runtime. Widgets like `Switch`, `Checkbox`, `Slider`, `Chip` carry an `enabled:
bool` struct field, but it only gates their local `.toggle()` / `.set_value()`
helpers and is **never written into `ViewModifier` or the lowered `ViewNode`**
(`submodules/astra-widgets/src/widgets/form_controls.rs`). `ViewModifier` has no
`enabled`/`disabled` field at all (`submodules/astra-widgets/src/core/view.rs`),
and `SemanticsState.disabled` is always `false` in practice.

`semantics_role_for(kind)` (`crates/astra/src/layout/reconcile.rs`) maps only
built-in kinds; a `container(..).on_click_id(..)` lowers to kind `"Container"`
and therefore reports `SemanticsRole::Group`, with no way for the caller to say
otherwise.

**In scope (v1):**

1. A unified, enabled-aware activation path for pointer + keyboard + a11y press.
2. Explicit `role` / `a11y_label` / `selected` / `disabled` declaration on any
   `View` (containers included), lowered into `ViewModifier` and surfaced in the
   semantics tree.
3. Disabled controls ignore all three activation paths uniformly, are skipped by
   Tab traversal and pointer focus, and report `SemanticsState.disabled = true`.
4. No regressions: text fields, splitter, scroll a11y, shortcuts, and the
   `EventOutcome { action, needs_redraw, handled }` contract keep working. This
   is additive and unifying, not a rewrite.

**Out of scope (v1):** the full GPUI-style directional command vocabulary
(`SelectUp/Down`, `ExtendSelection*`, `SelectPageUp/Down`, `Confirm { secondary }`).
See Decision D1 for why, and "Future work" for the extension seam.

---

## 2. Reference pattern (concept only, not ported)

`longbridge/gpui-kit` `crates/base/src/actions.rs` (Apache-2.0) defines a fixed,
named semantic-command vocabulary (`Confirm`, `Cancel`, `SelectUp/Down/...`,
`ExtendSelection*`) that pointer, keyboard, and a11y all dispatch through, and
its action dispatcher checks whether a command is *enabled in context* before
running it. That is immediate-mode GPUI code and must not be copied.

We adopt the **concept** for Astra's retained pipeline:

- One activation resolver that every input path calls.
- An explicit enabled bit checked before dispatch.
- Explicit role/label/state on controls.

We deliberately keep v1's command surface to a single "activate/press" command
plus the existing scroll/increment/decrement a11y actions already handled in
`scroll_runtime.rs`. The data model leaves room to grow the vocabulary later
(Decision D1).

---

## 3. Unified command model

### 3.1 Decision D1: reuse `action: String` + a new `enabled` bit (recommended)

**Recommendation: do NOT introduce a typed command enum in v1.** Keep the
existing `on_click: Option<String>` action identifier and add a single
`enabled` flag. Rationale:

- The whole input/callback system is already string-action based end to end:
  `ViewModifier.on_click` (`view.rs`), `HitTarget.action` (`hit_test.rs`),
  `EventOutcome.action` (`events.rs`), and the thread-local closure registry
  keyed by action string (`submodules/astra-widgets/src/core/callbacks.rs`).
  `ShortcutRegistry` also resolves to action strings. A typed command enum would
  either sit *beside* this (two parallel systems, the exact scatter we are
  removing) or force a churny rewrite of `HitTarget`, `EventOutcome`, the
  callback registry, and every `on_click_id` call site. That violates "additive
  / unifying, not a rewrite" and the scoped-diff rule in `AGENTS.md`.
- The thing actually missing is not a richer command *name*, it is one
  consistent *gate* (enabled) and one consistent *resolver*. Those are small.
- `EventOutcome.action` is public contract and is asserted all over the tests
  (`testing.rs`, `split_pane.rs`); keeping it as `Option<String>` preserves it.

So v1 adds:

- `ViewModifier.enabled: Option<bool>` (default `None` == enabled). Using
  `Option<bool>` (not `bool`) keeps `#[derive(Default)]` meaning "enabled" and
  keeps serialized nodes stable via `#[serde(default, skip_serializing_if =
  "Option::is_none")]`, matching the existing optional-field convention in
  `ViewModifier`.
- A single internal resolver `AstraApp::resolve_activation(node_id) ->
  Option<String>` that returns the node's action **only when the node is
  enabled**, shared by all three paths.

The extension seam for the fuller vocabulary (Decision D1b, future): the resolver
and the new `commands` module (see 5) are the single place a typed
`SemanticCommand` enum would later be introduced, mapping keys/gestures to
commands without touching call sites again. v1 ships the seam, not the enum.

### 3.2 `enabled` helper on `AstraApp`

Add one private helper used by every activation site:

```text
fn node_enabled(&self, id: u64) -> bool
    // true unless nodes[id].modifiers.enabled == Some(false)

fn resolve_activation(&self, id: u64) -> Option<String>
    // self.node_enabled(id).then(|| nodes[id].modifiers.on_click.clone()).flatten()
```

### 3.3 Where each path changes

- **Pointer** (`hit_test.rs`): `HitTarget` gains `enabled: bool` and `role`
  (see 4). `collect_targets` sets `enabled = node.modifiers.enabled != Some(false)`.
  `HitTestTree::dispatch_click` returns `action` only when the hit target is
  enabled, and sets focus only to enabled, focusable targets. `hit_test`
  continues to return the topmost target (a disabled control still swallows the
  click so controls behind it are not activated), but yields no action and no
  focus. `cycle_focus` / `focus_next` / `focus_prev` filter on
  `t.focusable && t.enabled`.
- **Keyboard** (`events.rs`): the `Enter`/`Space` arm calls
  `self.resolve_activation(fid)` instead of reading `target.action` directly.
  Because disabled controls are not focusable (3.4, Decision D2), a disabled
  control can never be the `focused_id`, but the resolver gate is kept as
  defense in depth.
- **Accessibility** (`scroll_runtime.rs`): `AccessibilityAction::Press` calls
  `self.resolve_activation(node_id)` instead of reading
  `node.modifiers.on_click`. `AccessibilityAction::Focus` additionally checks
  `node_enabled`.

Net effect: all three paths funnel through `resolve_activation`, so the enabled
gate is enforced in exactly one place.

### 3.4 Decision D2: disabled controls are not focusable and are skipped by Tab (recommended)

**Recommendation: disabled interactive controls do not take focus and are
skipped by `Tab` / `Shift+Tab`.** Rationale: this matches native platform
behavior on macOS AppKit and Windows (disabled controls are removed from the
keyboard loop), matches ARIA authoring practice for custom controls (a disabled
command button is typically not tabbable), and is the simplest consistent rule:
"disabled means inert to pointer, keyboard, and focus." We still emit the node
in the semantics tree with `disabled = true` so assistive tech can announce it
if the user navigates there by other means (e.g. screen-reader virtual cursor),
which is the behavior screen readers expect.

Trade-off considered: ARIA also permits `aria-disabled` focusable controls (so
screen-reader users can discover them). That is a reasonable future option, but
it needs a separate "focusable-but-inert" state and more careful dispatch. For
v1 the inert-and-skipped rule is simpler and safe. This is reversible (flip the
`focusable` computation), so no sign-off is required; flagged as the one place
reasonable people differ.

---

## 4. Explicit role / label / state on clickable containers

### 4.1 New `ViewModifier` fields

Add to `ViewModifier` (`submodules/astra-widgets/src/core/view.rs`), each
`#[serde(default, skip_serializing_if = "Option::is_none")]` to keep serialized
nodes and `PartialEq` stable:

- `role: Option<SemanticsRoleTag>` — explicit semantic role override.
- `a11y_label: Option<String>` — accessible name override (distinct from the
  visual `label`/text content and from `resource_key`).
- `selected: Option<bool>` — maps to `SemanticsState.checked` for
  selected/pressed/expanded-style controls.
- `enabled: Option<bool>` — from 3.1.

`SemanticsRoleTag` problem: `ViewModifier` lives in `astra-widgets`, which must
not depend on `astra-platform`'s `SemanticsRole` (that would invert the layering
in `AGENTS.md`; `astra-widgets` is a leaf that `astra` coordinates). **Decision
D3 (recommended):** define a small `#[non_exhaustive]` `enum SemanticsRoleTag`
inside `astra-widgets` (`core/semantics.rs`, new file) mirroring the roles users
can declare (`Button`, `Checkbox`, `Switch`, `Slider`, `Link`, `Tab`,
`MenuItem`, `ListItem`, `Group`, `Image`, `Header`). `astra` maps
`SemanticsRoleTag -> astra_platform::SemanticsRole` in `reconcile.rs`. This keeps
the dependency direction correct and lets the widget vocabulary and the platform
vocabulary evolve independently. Alternative rejected: re-exporting
`astra_platform::SemanticsRole` through `astra-widgets` would add a new crate
dependency edge purely for an enum and couple the two vocabularies.

Note `astra-platform::SemanticsRole` currently lacks `Link`, `Tab`, `MenuItem`,
`Header`, `Image`. **Decision D4 (recommended):** add the small missing variants
to `SemanticsRole` (it is `#[non_exhaustive]`-free today but additive variants
are safe here since it is matched exhaustively only in `semantics_role_for`,
which has a `_ =>` arm). Keep v1's declarable set to roles that already exist
(`Button`, `Checkbox`, `Switch`, `Slider`, `List`, `ListItem`, `Group`, `Text`)
plus `Link` to prove the override path end to end, and defer the rest. This
avoids growing the platform enum faster than it is exercised.

### 4.2 New `ViewExt` modifiers

Add to the `ViewExt` trait. Because `modifiers.rs` is already **466 lines**
(limit 500), these go in a **new sibling module** `core/modifiers/a11y.rs` with
`ViewExt` split via a supplementary trait or the new methods added to a second
`impl` block in a new file, re-exported so `use ...::ViewExt` keeps working.
(See 5 for the exact module layout decision.)

API, consistent with existing concise modifier ergonomics (`pad`, `rounded`,
`on_click_id`):

```text
.role(SemanticsRoleTag)      // e.g. .role(SemanticsRoleTag::Button)
.a11y_label(impl Into<String>)
.selected(bool)
.disabled(bool)              // sets enabled = Some(!disabled)
.enabled(bool)               // sets enabled = Some(enabled); mirror for symmetry
```

`.disabled(true)` and `.enabled(false)` are equivalent; both set
`modifiers.enabled = Some(false)`. Providing `.disabled(..)` matches the task's
requested spelling and the widget builders' existing `.enabled(..)`.

Rationale for `.a11y_label` as a separate name: `label` is already overloaded
(the visual `ViewNode.label` carries encoded widget state like `"Save:true"` for
switches), and `.resource_key` handles localization. A dedicated accessible-name
override keeps intent visible (CONTRIBUTING: "make intent visible").

### 4.3 Lowering role/label/state into semantics

Two lowering sites must both honor the new fields (they already duplicate the
`SemanticsNode` construction and must stay in sync):

- **Mount**: `lower_single_node` in `crates/astra/src/layout/mount.rs` (builds
  the `SemanticsNode` with `semantics_role_for(&node.kind)` and
  `resolve_semantics_label`).
- **Reconcile patch**: `apply_node_patch` in
  `crates/astra/src/runtime/retained.rs` (the `patch.semantics_changed` branch,
  same construction).

Introduce one shared helper in `reconcile.rs` so both call the same code:

```text
fn semantics_role_for_node(node) -> SemanticsRole
    // node.modifiers.role.map(map_tag).unwrap_or_else(|| semantics_role_for(&node.kind))

fn semantics_label_for_node(node, env) -> String
    // node.modifiers.a11y_label.clone().unwrap_or_else(|| resolve_semantics_label(node, env))

fn semantics_state_for(node, previous) -> SemanticsState  // extend existing fn
    // state.disabled = node.modifiers.enabled == Some(false)
    // if let Some(sel) = node.modifiers.selected { state.checked = Some(sel) }
    // keep existing SplitDivider value logic
```

`semantics_role_for(kind)` stays as the fallback (unchanged signature) so
built-in kinds behave exactly as before; only the per-node override is new.

### 4.4 Make reconcile detect the new fields

`node_patch` in `reconcile.rs` computes `semantics_changed`. Extend it so a
change to `role`, `a11y_label`, `selected`, or `enabled` sets
`semantics_changed = true`. Also extend `paint_changed` is already
`prev.modifiers != incoming.modifiers`, so paint invalidation is covered; but
`enabled` changes may alter hit-testing (focusability), so a change to `enabled`
must also force a hit-target rebuild — which already happens whenever any patch
exists (`retained.rs` rebuilds `hit_targets` when `!patches.is_empty()`), so no
extra work beyond ensuring the patch is emitted.

Zero-work repeat-frame invariant: because the new fields are `Option` and
default `None`, an unchanged tree produces byte-identical `ViewModifier`s,
`node_patch` returns `None`, and `diff_same_topology` reports all-unchanged. A
test asserts this explicitly (7).

### 4.5 Making containers interactive hit targets

`collect_targets` in `hit_test.rs` currently treats a node as interactive if it
has `on_click`/hover/etc. or is one of a fixed kind list. A
`container(..).on_click_id(..)` already has `on_click`, so it is already a hit
target — but it is **not focusable** (focusable is a fixed kind list). For a
custom clickable container to be keyboard-activatable and a11y-focusable, make a
node focusable when it has an explicit interactive role OR an `on_click` with a
declared `role`. **Decision D5 (recommended):** a node becomes focusable if it
is in the existing focusable-kind list, OR `modifiers.role` denotes an
interactive role (`Button`, `Checkbox`, `Switch`, `Slider`, `Link`, `Tab`,
`MenuItem`, `ListItem`) — always gated by `enabled`. This is the minimal rule
that makes "declare a role to get a real control" work, and it keeps plain
decorative containers (no role) non-focusable.

---

## 5. File-by-file change map

All files stay ≤ 500 lines; where a file would exceed it, a new module is
introduced. Current line counts are noted.

### astra-platform

- `submodules/astra-platform/src/os_services/accessibility.rs` (297 lines):
  add the few missing `SemanticsRole` variants used by v1 (at minimum `Link`;
  D4). `SemanticsState` already has `disabled` and `checked` — no struct change
  needed. Update the module's unit tests to cover a disabled node round-trip.

### astra-widgets

- `submodules/astra-widgets/src/core/view.rs` (211 lines): add four optional
  fields to `ViewModifier` (`role`, `a11y_label`, `selected`, `enabled`) with
  `#[serde(default, skip_serializing_if = "Option::is_none")]`. +~8 lines, well
  under limit.
- `submodules/astra-widgets/src/core/semantics.rs` (**new**): define
  `SemanticsRoleTag` (D3) + a helper to classify interactive roles
  (`SemanticsRoleTag::is_interactive`). Small file.
- `submodules/astra-widgets/src/core/modifiers/a11y.rs` (**new**): the
  `.role` / `.a11y_label` / `.selected` / `.disabled` / `.enabled` methods.
  `modifiers.rs` is 466 lines; adding ~45 lines would breach 500, so the new
  methods live in a submodule. Convert `core/modifiers.rs` into
  `core/modifiers/mod.rs` (or add a `#[path]`/`mod a11y;` include) so `ViewExt`
  gains the methods while `use astra_widgets::ViewExt` and the blanket
  `impl<V: View> ViewExt for V {}` stay intact. **Decision D6 (recommended):**
  split by moving the a11y methods into a `mod a11y { }` included from
  `modifiers.rs`, keeping one `trait ViewExt` definition (default methods can be
  defined across an `include!`-free `mod` only if in the same trait block, so
  physically place the new default methods in the same trait via a child
  `mod`-level `impl`-free include). If keeping a single trait block in one file
  is cleaner, instead relocate ~30 lines of unrelated existing methods
  (e.g. the text-only `wrap`/`ellipsis`/`max_lines`/`text_align`/`line_height`
  group) into a new `core/modifiers/text.rs`, bringing `modifiers.rs` under 500
  with the new a11y methods added in place. The implementing coder picks
  whichever split keeps `ViewExt` a single coherent trait and every file ≤ 500;
  both satisfy the constraints. Record the chosen split in the PR description.
- `submodules/astra-widgets/src/core/mod.rs`: `pub mod semantics;` and re-export
  `SemanticsRoleTag`.
- `submodules/astra-widgets/src/lib.rs`: re-export `SemanticsRoleTag` at crate
  root (so `astra-widgets::SemanticsRoleTag` resolves, matching how
  `ButtonStyle`, `CrossAlign`, etc. are surfaced).
- `submodules/astra-widgets/src/widgets/form_controls.rs` (377 lines): make the
  existing `enabled` field actually propagate — in each `impl View for {Switch,
  Checkbox, RadioGroup, Slider, Chip, SegmentedControl, DropdownSelect}`, set
  `modifiers.enabled = Some(false)` when `!self.enabled` before building the
  leaf node. +~1 line per widget. This closes the gap where `.enabled(false)`
  was silently dropped. Keep `controls.rs::Checkbox` (the lighter descriptor)
  behavior unchanged unless it also grows an `enabled` field (it currently does
  not; leave it).

### astra (crates/astra)

- `crates/astra/src/runtime/hit_test.rs` (299 lines): add `enabled: bool` and
  `role: Option<SemanticsRoleTag>` to `HitTarget`; set them in
  `collect_targets`; make `focusable` depend on enabled + role (D5); gate
  `dispatch_click` action/focus on `enabled`; filter `cycle_focus` on
  `t.focusable && t.enabled`. `hit_test` still returns a disabled topmost target
  (swallows the event) but yields no action. +~25 lines.
- `crates/astra/src/runtime/events.rs` (**406 lines — near limit**): change only
  the `Enter`/`Space` arm to call a new `self.resolve_activation(fid)`. Put
  `node_enabled` + `resolve_activation` in a **new small module**
  `crates/astra/src/runtime/commands.rs` (the seam named in 3.1) rather than
  growing `events.rs`. `events.rs` change is ~2 lines (swap the inline lookup for
  the helper call).
- `crates/astra/src/runtime/commands.rs` (**new**): `impl AstraApp` with
  `node_enabled`, `resolve_activation`, and a documented extension note pointing
  at the future `SemanticCommand` seam (D1b). ~40 lines. Wire `mod commands;` in
  `crates/astra/src/runtime/mod.rs`.
- `crates/astra/src/layout/scroll_runtime.rs` (**456 lines — near limit**):
  `AccessibilityAction::Press` and `::Focus` call `resolve_activation` /
  `node_enabled`. Net change is roughly line-neutral (replacing the inline
  `node.modifiers.on_click.clone()` with a helper call). If any addition risks
  crossing 500, move the `Press`/`Focus` arms into a small helper in
  `commands.rs`.
- `crates/astra/src/layout/reconcile.rs` (340 lines): add
  `map_role_tag(SemanticsRoleTag) -> SemanticsRole`, `semantics_role_for_node`,
  `semantics_label_for_node`; extend `semantics_state_for` for `disabled` +
  `selected`; extend `node_patch`'s `semantics_changed` to include the new
  fields. +~35 lines.
- `crates/astra/src/layout/mount.rs` (149 lines): `lower_single_node` uses
  `semantics_role_for_node` / `semantics_label_for_node` / extended
  `semantics_state_for`. ~3 changed lines.
- `crates/astra/src/runtime/retained.rs` (124 lines): `apply_node_patch`
  `semantics_changed` branch uses the same three helpers. ~3 changed lines.
- `crates/astra/src/prelude.rs`: re-export `SemanticsRoleTag` so
  `use astra::prelude::*;` makes `.role(SemanticsRoleTag::Button)` ergonomic.
- `crates/astra/src/testing.rs` / `SceneSnapshot`: no API change required;
  `semantics` already exposes `role`, `label`, and `state` (including
  `disabled`/`checked`). Tests read these directly.

### docs

- `docs/COOKBOOK.md`: add a new recipe (8). Already wired as a doctest via
  `crates/astra-app/src/lib.rs` (`#[doc = include_str!("../../../docs/COOKBOOK.md")]`).

---

## 6. Red to green task breakdown

Each feature is independently testable and ends with the full gate on Linux:

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.92.0-x86_64-unknown-linux-gnu \
  CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/astra-target
cargo test --workspace --locked \
  && cargo run -p astra --example counter --locked \
  && cargo clippy --all-targets --locked -- -D warnings \
  && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked
```

### FEAT-000 — Environment baseline (chore)
Confirm the pinned-toolchain build/test/clippy/doc gate is green before any
change, so later failures are attributable. Steps: run the four gate commands
above verbatim. Acceptance: all four pass. (This is the mandatory first feature;
no code changes.)

### FEAT-A — Data model: `enabled` + explicit role/label/state (feat)
Red first: add a disabled-activation test and a custom-role test that fail to
compile / fail assertions, then implement.
- Add `role`/`a11y_label`/`selected`/`enabled` to `ViewModifier` (`view.rs`).
- Add `SemanticsRoleTag` (`core/semantics.rs`) + crate re-exports.
- Add `.role`/`.a11y_label`/`.selected`/`.disabled`/`.enabled` to `ViewExt`
  (module split per D6; keep every file ≤ 500).
- Propagate the existing widget `enabled` fields into `modifiers.enabled`
  (`form_controls.rs`).
- Add any missing `SemanticsRole` variants used (`accessibility.rs`, D4).
- Re-export `SemanticsRoleTag` from `astra::prelude`.
Acceptance: `cargo build --workspace --locked` passes; unit test in
`core/modifiers/tests` asserts each modifier writes the expected field; a
`form_controls` unit test asserts `Switch::new(..).enabled(false).into_node()`
yields `modifiers.enabled == Some(false)`. Ends with full gate.

### FEAT-B — Semantics lowering honors role/label/state (feat)
- Add `map_role_tag`, `semantics_role_for_node`, `semantics_label_for_node`;
  extend `semantics_state_for` (disabled + selected) in `reconcile.rs`.
- Use them in both `mount.rs::lower_single_node` and
  `retained.rs::apply_node_patch`.
- Extend `node_patch` `semantics_changed` for the new fields.
Acceptance (headless `TestScene`): a `container(..).on_click_id("x")
.role(SemanticsRoleTag::Button).a11y_label("Toggle grid")` reports
`role == SemanticsRole::Button` and `label == "Toggle grid"` (not `Group`); a
`.selected(true)` control reports `state.checked == Some(true)`; a
`.disabled(true)` control reports `state.disabled == true`. A repeat identical
frame reports zero patches / zero repaint (zero-work invariant). Ends with gate.

### FEAT-C — Unified enabled-aware activation across pointer/keyboard/a11y (feat)
- New `crates/astra/src/runtime/commands.rs` with `node_enabled` +
  `resolve_activation`; wire `mod commands;`.
- `hit_test.rs`: `HitTarget.enabled`/`role`; focusable depends on enabled+role
  (D5); gate `dispatch_click` and focus; filter `cycle_focus`.
- `events.rs`: `Enter`/`Space` arm uses `resolve_activation`.
- `scroll_runtime.rs`: `AccessibilityAction::Press`/`Focus` use the helpers.
Acceptance (headless): for one enabled custom-role container, pointer press,
`Enter`, `Space`, and `AccessibilityAction::Press` all return the same
`EventOutcome.action`. For a disabled control, all four return `action == None`
and `handled` reflects "swallowed, not activated"; `Tab`/`Shift+Tab` never land
on it; `dispatch_accessibility_action(Focus)` is refused. Existing
button/checkbox/switch activation and the SplitPane/scroll a11y tests still
pass. Ends with gate.

### FEAT-D — Cookbook recipe + regression test sweep (docs)
- Add the COOKBOOK recipe (8), compiled as a doctest.
- Add the dedicated integration test file (7) if not already added under FEAT-C.
Acceptance: `cargo test --doc -p astra-app --locked` passes; the new
`crates/astra/tests/accessible_commands.rs` passes; full gate green.

Ordering: FEAT-000 → A → B → C → D. A is a prerequisite for B and C; B and C both
depend on A but are otherwise independent (B is pure semantics lowering, C is
activation routing) and could be parallelized if needed. D depends on A–C.

---

## 7. Tests (headless, `TestScene` / `DeclarativeHost`)

New file `crates/astra/tests/accessible_commands.rs` (follows the style of
`crates/astra/tests/split_pane.rs`: `use astra::prelude::*;` +
`use astra::testing::TestScene;`, build a view, read `SceneSnapshot.semantics`
and `hit_targets`). Cases:

1. **One action, three inputs.** Build `container(text("Grid"))
   .on_click_id("toggle").role(SemanticsRoleTag::Button)`. Assert pointer press
   (via `scene.click_action("toggle")`), a synthesized `Enter` `KeyDown` after
   focusing it, a `Space` `KeyDown`, and
   `host.dispatch_accessibility_action(id, AccessibilityAction::Press)` each
   return `EventOutcome.action == Some("toggle")`.
2. **Disabled ignores all three + announced disabled.** Same container with
   `.disabled(true)`. Assert all three activation paths return `action == None`;
   assert the semantics node reports `state.disabled == true`; assert the node
   is absent from the focusable set (focusing via `Tab` does not select it).
3. **Custom container reports explicit role + label.** Assert
   `role == SemanticsRole::Button` and label equals the `.a11y_label(..)` value,
   proving `semantics_role_for` no longer defaults it to `Group`.
4. **Tab traversal skips disabled.** A row of three role-Button containers with
   the middle one `.disabled(true)`. Repeated `Tab` cycles only the two enabled
   ones, in order, wrapping correctly; `Shift+Tab` mirrors it.
5. **Zero-work repeat frame.** Mount a view containing enabled and disabled
   accessible containers, render an identical frame, assert
   `snapshot.reconcile.patched == 0` and `profile.nodes_repainted == 0 &&
   layouts_recomputed == 0` (mirrors the assertion style in
   `resource_env_rtl.rs`).
6. **Existing controls unaffected.** `button("Save").on_click_id("save")`,
   `checkbox("A", true)`, `switch("B", true)` still activate via pointer, still
   report their built-in roles, and `click_action`/`click_label` behave as the
   `testing.rs` doctest asserts.
7. **Selected state.** A `.role(SemanticsRoleTag::Checkbox).selected(true)`
   container reports `state.checked == Some(true)`; toggling to `.selected(false)`
   produces exactly one semantics patch and `state.checked == Some(false)`.

Add/extend unit tests close to the code they cover: modifier-writes test in
`core/modifiers` tests; `form_controls` enabled-propagation test; an
`accessibility.rs` disabled-node round-trip (serde) test.

Each assertion must fail if the implementation is reverted (e.g. test 2 fails if
the enabled gate is removed, because the action would come back).

---

## 8. Docs: COOKBOOK recipe (doctest-compiled)

Add to `docs/COOKBOOK.md` a recipe "A custom accessible clickable control":

- A `container(..)`/`box_view()` with `.on_click(..)`, `.role(
  SemanticsRoleTag::Button)`, `.a11y_label("Toggle grid view")`, and a
  `.disabled(is_busy)` driven by a signal.
- Prose: why `.role` + `.a11y_label` matter (otherwise it announces as a group),
  that `.disabled(true)` makes it inert to pointer, keyboard, and a11y and
  announces disabled, and that the same enabled command backs all input paths.
- The code block must be ` ```rust ` (default, compiled) using only
  `astra::prelude::*`, matching the blessed-API rule in `AGENTS.md`. Verify it
  compiles via `cargo test --doc -p astra-app --locked` (the file is already
  included there). Do not use `rust,ignore` unless genuinely feature-gated.

---

## 9. Risks, open questions, and decisions

Recommended defaults are chosen so work can proceed without maintainer sign-off,
except where flagged irreversible.

- **D1 — String action + `enabled` bit vs typed command enum.** Recommend
  string + bit (3.1). Reversible: a typed `SemanticCommand` can be layered onto
  the `commands.rs` seam later without touching call sites. Not irreversible; no
  sign-off needed.
- **D2 — Disabled = not focusable + Tab-skipped.** Recommended (3.4). Reversible
  (one boolean in `collect_targets`). The alternative (focusable `aria-disabled`)
  is a deliberate future option. No sign-off needed.
- **D3 — `SemanticsRoleTag` in `astra-widgets`, mapped in `astra`.** Recommended
  to preserve crate layering (4.1). Internal; reversible. No sign-off.
- **D4 — Add a few `SemanticsRole` variants.** Recommend adding only what v1
  exercises (at least `Link`). `SemanticsRole` is `Serialize`/`Deserialize`;
  adding variants is backward compatible for serialization but **a persisted
  older tree is unaffected and newer variants simply won't appear in old data**.
  Low risk. No sign-off; keep the set minimal.
- **D5 — Role implies focusable.** Recommended (4.5). Keeps decorative
  containers non-focusable while making declared controls real. Reversible.
- **D6 — How to split `ViewExt` to stay ≤ 500 lines.** Two acceptable splits
  given; coder picks the one that keeps `ViewExt` a single coherent trait. No
  behavior impact. No sign-off.
- **Risk — two lowering sites drift.** `mount.rs` and `retained.rs` both build
  `SemanticsNode` independently. Mitigation: route both through the shared
  `semantics_*_for_node` helpers (4.3); a test (7, case 7) catches drift by
  checking a reconciled `selected` toggle matches a fresh mount.
- **Risk — near-limit files (`events.rs` 406, `scroll_runtime.rs` 456).**
  Mitigation: push new logic into `commands.rs` and keep edits to those two
  files to helper-call swaps. If `scroll_runtime.rs` still risks 500, relocate
  the `Press`/`Focus` arms into `commands.rs`.
- **Risk — zero-work repeat-frame regression.** New `Option` fields default
  `None`, so identical trees stay byte-identical. Guarded by test 5. If a future
  non-`Option` field is added, this invariant must be re-checked.
- **Open question (non-blocking) — accessible-name precedence.** v1 rule:
  `.a11y_label` overrides; otherwise fall back to `resolve_semantics_label`
  (which already strips widget-state suffixes). If a localized accessible name is
  later needed, `.a11y_label` should gain a `resource_key` variant; deferred.
- **Irreversible actions: none.** All changes are additive to internal data
  structures and public modifiers; no data migration, no on-disk format break,
  no destructive step. Proceed on the recommended defaults.

---

## 10. Future work (explicitly out of v1 scope)

- Introduce a typed `SemanticCommand` vocabulary (`Confirm { secondary }`,
  `Cancel`, `SelectUp/Down/Left/Right`, `SelectFirst/Last`, `SelectPageUp/Down`,
  `ExtendSelection*`) layered on the `commands.rs` seam, with key/gesture → command
  mapping centralized there.
- `aria-disabled`-style focusable-but-inert controls (D2 alternative).
- Localized accessible names (`.a11y_label` + `resource_key`).
- Expand `SemanticsRole` to the full declarable set (`Tab`, `MenuItem`,
  `Header`, `Image`, ...) as real controls start using them.
