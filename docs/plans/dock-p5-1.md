# Implementation plan: P5.1 — `Tab`/`TabList` roles + keyboard edge-dock

Status: planning. Finishes the two items deferred from the P5 Dock feature
(see `docs/plans/dock-layout.md` §1.5/§7). Single scoped PR on `astra-ui`.

## 0. Verified current state

- **Tab semantics:** `submodules/astra-widgets/src/layout/dock/view.rs` assigns dock tabs
  `SemanticsRoleTag::ListItem` (line ~154) and the tab bar maps (via `semantics_role_for` on
  the `"DockTabBar"` kind) to `List`. The platform `SemanticsRole` enum
  (`submodules/astra-platform/src/os_services/accessibility.rs`) has `List`, `ListItem`,
  `Button`, `Splitter`, `Link`, etc., but **no `Tab`/`TabList`**.
- **Role plumbing:** `SemanticsRoleTag` (`submodules/astra-widgets/src/core/semantics.rs`,
  `#[non_exhaustive]`) is mapped to `SemanticsRole` by `map_role_tag` in
  `crates/astra/src/layout/reconcile.rs` (has a `_ => Group` fallback for unmapped tags).
  `is_interactive()` on the tag drives focusability.
- **Keyboard tab moves:** `crates/astra/src/layout/dock_input.rs::handle_dock_tab_key` handles
  `Ctrl+Arrow` (reorder in pane) and `Ctrl+Shift+Arrow` (move to adjacent pane), emitting
  `…:movetab:…` actions. It is dispatched from `crates/astra/src/runtime/events.rs:284` under
  `mods.primary` for a focused `"DockTab"`.
- **Split-out already exists for drag:** `encode_drop_action` (same file) emits
  `…:splittab:{src}:{key}@{pane}:{h|v}` for a `DropIntent::Split`, resolved by the caller via
  `DockLayout::split_with_tab(tab, axis)`. **The keyboard path never emits `splittab` — that is
  the missing "keyboard edge-dock".**
- **Modifiers available:** `KeyMods { primary, shift, alt }`. `alt` is unused by the dock tab
  handler today, so it is free for the split-out gesture.

## 1. Part A — `Tab` and `TabList` semantics roles

### 1.1 Platform (`astra-platform`)
Add two variants to `SemanticsRole` (`os_services/accessibility.rs`), with doc comments mapping
to platform a11y trees:
```rust
/// Selectable tab inside a tab list (macOS AX `AXRadioButton`/tab, AccessKit `Tab`, ARIA `role="tab"`).
Tab,
/// Container of selectable tabs (AccessKit `TabList`, ARIA `role="tablist"`).
TabList,
```
`SemanticsRole` is a plain enum used in matches; adding variants may surface non-exhaustive
match warnings — grep every `match .* SemanticsRole` and add arms (likely only in
`astra-platform`'s own AccessKit/AX bridges and any `get_all_by_role`-style test helpers).

### 1.2 Widgets (`astra-widgets`)
Add matching tags to `SemanticsRoleTag` (`core/semantics.rs`):
```rust
/// Selectable tab within a tab list.
Tab,
/// Container of selectable tabs.
TabList,
```
Extend `is_interactive()` so `Tab` is interactive (focusable/activatable like `ListItem`/`Button`);
`TabList` is a non-interactive container (like `List`). Keep the enum `#[non_exhaustive]`.

### 1.3 Mapping (`astra`)
Add arms to `map_role_tag` (`reconcile.rs`): `Tab => Tab`, `TabList => TabList`. The existing
`_ => Group` fallback stays for forward-compat.

### 1.4 Dock view (`astra-widgets/src/layout/dock/view.rs`)
Change the tab item role from `ListItem` to `Tab`. The tab bar: today `"DockTabBar"` maps to
`List` inside `semantics_role_for` (`reconcile.rs`); change that arm so `"DockTabBar"` maps to
`TabList`. The active tab keeps `.selected()` (already flows to `SemanticsState.checked` /
selected), which is exactly the tab "selected" state screen readers announce. Close button stays
`Button`.

### 1.5 Decision A1 (recommended): roles only, no behavior change
Switching `ListItem`→`Tab` / `List`→`TabList` changes only the announced role and keeps all
existing interaction (activate/close/selected) intact. No hit-test or focus change: `Tab` is
interactive like `ListItem` was, so `collect_targets` focusability is unchanged. This keeps the
diff minimal and the zero-work invariant trivially intact (role is a static per-node attribute,
byte-stable across identical frames).

## 2. Part B — keyboard edge-dock (split a tab out via keyboard)

### 2.1 Gesture
Add to `handle_dock_tab_key` an `alt` branch: when `Alt` (not Shift) is held with an arrow on a
focused `"DockTab"`, emit a `splittab` action — the keyboard equivalent of dragging a tab to a
pane edge. Axis follows the arrow:
- `Ctrl+Alt+Left` / `Ctrl+Alt+Right` → split **Horizontal** (side-by-side), new pane on that side.
- `Ctrl+Alt+Up` / `Ctrl+Alt+Down` → split **Vertical** (stacked).

Mirror the drag encoding so the caller resolves it identically:
`format!("{prefix}:splittab:{pane}:{tab_key}@{pane}:{ax}")` where `ax` is `"h"`/`"v"`. (The
drag form targets a destination pane; for keyboard the source pane is both source and the split
target — `split_with_tab` splits the tab's own pane, which matches `DockLayout::split_with_tab`'s
signature of `(tab, axis)`.)

Guard: `split_with_tab` requires the source pane to have ≥2 tabs (splitting the only tab is a
no-op in the model). The handler should still emit the action (the caller's model call is the
authority and already returns `None`/does nothing for a 1-tab pane); OR, to avoid a dead action,
check the pane tab count (already available via `pane_tab_counts`) and return `None` (unhandled)
when the pane has <2 tabs. **Decision B1 (recommended):** check the count and only emit when ≥2,
so a focused lone tab doesn't swallow the key. Document it.

### 2.2 Signature change
`handle_dock_tab_key(&mut self, tab_id, key, shift)` → add an `alt: bool` parameter (or pass
`mods`). Update the single call site in `events.rs:285` to pass `mods.alt`. Precedence: `alt`
(split-out) takes priority over `shift` (move-to-adjacent) when both are held, or treat
`alt+shift` as undefined and ignore — **Decision B2 (recommended):** `alt` wins; if `alt` is set,
do the split-out branch and ignore `shift`.

### 2.3 Dispatch
No change to `events.rs` beyond passing `mods.alt`: the `mods.primary && is_dock_tab` guard
already routes here. `Ctrl+Alt+Arrow` satisfies `mods.primary` (Ctrl/Cmd) + `mods.alt`.

### 2.4 Determinism / zero-work
This path only fires on an actual key event and returns an action string; it performs no layout
or paint itself (the caller re-renders after mutating the model, as with the existing drag/move
actions). Unchanged frames are unaffected. No new per-node state, no label changes.

## 3. File-by-file change map (all ≤500 lines; scoped diff)

- `submodules/astra-platform/src/os_services/accessibility.rs` — add `Tab`, `TabList` to
  `SemanticsRole`; fix any now-non-exhaustive matches in this crate's AX/AccessKit bridges.
- `submodules/astra-widgets/src/core/semantics.rs` — add `Tab`, `TabList` to `SemanticsRoleTag`;
  extend `is_interactive()`.
- `submodules/astra-widgets/src/layout/dock/view.rs` — tab item role `ListItem` → `Tab`.
- `crates/astra/src/layout/reconcile.rs` — `map_role_tag`: add `Tab`/`TabList` arms;
  `semantics_role_for`: `"DockTabBar"` → `TabList`.
- `crates/astra/src/layout/dock_input.rs` — `handle_dock_tab_key`: add `alt` param + split-out
  branch emitting `splittab`; ≥2-tab guard.
- `crates/astra/src/runtime/events.rs` — pass `mods.alt` to `handle_dock_tab_key`.
- `crates/astra/tests/dock_layout.rs` — new tests (§5).
- `docs/COOKBOOK.md` — extend the dock recipe with a one-line note on keyboard edge-dock + the
  new roles (keep it a compiled doctest; no API shape change needed, so likely a prose addition).
- `CHANGELOG.md` — Unreleased/Added line.

No new public builder API; `dock(..)`/`DockView` surface is unchanged. Role change is internal to
how the dock lowers; `splittab` keyboard action reuses the existing caller contract.

## 4. Red→green task breakdown

- **FEAT-A — Roles.** Add `Tab`/`TabList` to platform + widgets + mapping + dock view; fix
  non-exhaustive matches. Red: a test asserting a dock tab reports `SemanticsRole::Tab` and the
  bar reports `TabList`. Green: the mapping. Run gate.
- **FEAT-B — Keyboard edge-dock.** Add the `alt` split-out branch + call-site + guard. Red: a test
  that `Ctrl+Alt+Right` on a focused tab in a ≥2-tab pane yields a `splittab:…:h` action, and that
  a lone-tab pane yields no action. Green: the handler. Run gate.
- **FEAT-C — Docs + sweep.** COOKBOOK note, CHANGELOG, zero-work regression test, full gate.

Each FEAT ends with the full four-command gate (with the now-active workspace lints).

## 5. Tests (headless, `TestScene`/`DeclarativeHost`)

1. `dock_tab_reports_tab_role`: render a dock; the active tab's semantics role is `Tab`, the tab
   bar is `TabList`, the active tab is `selected`.
2. `dock_tab_role_unchanged_interaction`: clicking a `Tab` still activates it; close still works
   (guards against the role change breaking activation/focus).
3. `keyboard_edge_dock_splits_tab`: focus a tab in a 2-tab pane; `Ctrl+Alt+Right` →
   action `…:splittab:{pane}:{key}@{pane}:h`; `Ctrl+Alt+Down` → `…:v`.
4. `keyboard_edge_dock_noop_on_lone_tab`: focus the only tab in a pane; `Ctrl+Alt+Right` returns
   no action / unhandled (per Decision B1).
5. `keyboard_edge_dock_alt_beats_shift`: `Ctrl+Alt+Shift+Right` does the split-out, not the move.
6. `dock_roles_zero_work_repeat`: render twice unchanged → `layouts_recomputed == 0`,
   `nodes_repainted == 0` (role is static, must not dirty).
7. Existing dock tests (activation, close, move, nested, divider resize, zero-work) stay green —
   the role change must not regress them.

## 6. Decisions (all recommended defaults; nothing irreversible)

- **A1** — Role swap is announcement-only; interaction/focus unchanged. (Recommended.)
- **B1** — Keyboard split-out only emits for panes with ≥2 tabs; lone tab = unhandled. (Recommended.)
- **B2** — When `alt` and `shift` are both held, `alt` (split-out) wins. (Recommended.)
- **B3** — Gesture is `Ctrl/Cmd+Alt+Arrow` (reuses the `primary && is_dock_tab` route; `alt`
  distinguishes split-out from reorder/move). (Recommended; easy to rebind later — just a match.)

All changes are additive (two enum variants, one param, one branch) + an internal role swap. No
serialization/format change, no public builder API change, so nothing is hard to reverse.

## 7. Verification gate (must pass on Linux, lints now active)

```
export PATH="$HOME/.cargo/bin:$PATH" RUSTUP_TOOLCHAIN=1.92.0-x86_64-unknown-linux-gnu \
  CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/astra-target
cargo test --workspace --locked \
  && cargo run -p astra --example counter --locked \
  && cargo clippy --all-targets --locked -- -D warnings \
  && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked
```
