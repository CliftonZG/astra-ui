# What Astra can learn from Flutter and Compose Multiplatform

Source review, 2026-12-22. Flutter `0d79124d4a3`, Compose Multiplatform `68f7214b0a`,
and Astra `72c54d8` plus local development changes. The probe below ran against
the existing local Astra debug library on macOS. Flutter and Compose were read,
not built or benchmarked. The [Compose checkout](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/compose/README.md)
points to separate repositories for Compose core and Skiko. Its Gradle plugin
also delegates hot reload. The conclusions here concern the code in this checkout.

Implementation has started: see [progress and verification](FRAMEWORK_IMPROVEMENTS.md).
The layout/action regressions below are now fixed, and sibling-local keyed
identity is implemented. Broader localization, virtualization and desktop-control
work remains outstanding.

## First fix: a retained update must agree with a fresh mount

I measured the hit rectangles of two clickable labels after changing **one**
property at a time. Each case started from a fresh host, a 300 × 50 row, a
40-point first label, a 30-point second label, a gap of 5 and no padding.

| Change | Second label x after `reconcile` | Second label x on fresh `mount` |
|---|---:|---:|
| None | 45 | 45 |
| First width 40 → 100 | 45 | 105 |
| Gap 5 → 20 | 45 | 60 |
| Horizontal padding 0 → 10 | 45 | 55 |

The first label's hit width also stayed at 40 after the width edit. This is a
geometry result; the probe did not capture pixels. A view that always calls
`mount` can pass a live-edit test while `reconcile` still fails.

Reproduction for an Astra integration test:

```rust
use astra::prelude::*;

fn row(width: f32, gap: f32, pad: f32) -> impl View {
    hstack(gap)
        .push(text("a").size(width, 20.).on_click_id("a"))
        .push(text("b").size(30., 20.).on_click_id("b"))
        .pad_xy(pad, 0.)
        .size(300., 50.)
}

#[test]
fn retained_geometry_matches_fresh_mount() {
    let bounds = Constraints { max_width: 300., max_height: 50. };
    for (width, gap, pad) in [(40., 5., 0.), (100., 5., 0.), (40., 20., 0.), (40., 5., 10.)] {
        let mut retained = DeclarativeHost::default();
        retained.mount(row(40., 5., 0.), bounds);
        retained.reconcile(row(width, gap, pad), bounds);
        let mut fresh = DeclarativeHost::default();
        fresh.mount(row(width, gap, pad), bounds);
        assert_eq!(retained.hit_targets.targets(), fresh.hit_targets.targets(),
                   "width={width}, gap={gap}, pad={pad}");
    }
}
```

**Cause to address.** [Mount](../crates/astra/src/mount.rs) creates a layout node
with container spacing and applies layout modifiers. [Diffing](../crates/astra/src/reconcile.rs)
omits explicit width, height and edge padding from `layout_changed`. It detects
spacing, but [patch application](../crates/astra/src/lib.rs) only sets intrinsic
size for layout patches. Adding more comparisons alone cannot update a flex gap.

Flutter separates [layout, paint and semantics invalidation](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/rendering/object.dart#L2663).
Adopt that distinction with one shared conversion from widget properties to
layout inputs. Compare those inputs and patch the existing layout node, keeping
its parent and children. Preserve the current paint-only path for a color edit.
Test both directions, including removing a modifier. Require matching hit targets,
clip bounds and semantics, zero remounts for these edits, and zero new layout work
on a repeat frame. Then migrate one real pane to `reconcile` and compare profiles.

## Next: give state a stable owner

Flutter's [`canUpdate`](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/widgets/framework.dart#L386)
compares type and key. Its [child update algorithm](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/widgets/framework.dart#L4192)
matches the unchanged ends before indexing the changed middle. The Compose
[chat example](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/examples/chat/shared/src/commonMain/kotlin/Messages.kt#L31)
keeps list scroll state separately and keys each message by domain ID.

Astra's [view tree](../submodules/astra-widgets/src/view.rs) uses positional
IDs. Changing child count can trigger a full mount. Named fields and scroll IDs
already recover selected state; use that behavior as a compatibility test.

* Add optional sibling-local keys to `astra-widgets`. Match by parent, key and
  compatible kind. Keep the fast positional path for static siblings. Diagnose
  duplicate keys with the parent path in development.
* In `astra`, retain focus, selection and IME composition only for surviving,
  compatible controls. Cancel capture and dispose bindings for removed nodes.
  Keep host-owned work, such as a terminal session, outside the view lifecycle.
* Test inserting, reordering and deleting rows while editing row B. B must keep
  its draft through reorder; a different row occupying its old index must never
  inherit it. Changing locale must leave row identity intact.

Keep four identities separate: a domain key owns state, an action ID routes
input, a resource key selects a translation, and a literal slot addresses a
temporary edit within one compiled function.

## Make hot reload explain itself

Flutter's [runner](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter_tools/lib/src/run_hot.dart#L1104)
records phase timings, rejects failed updates and separately reassembles views.
Compose's [Gradle integration](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/gradle-plugins/compose/src/main/kotlin/org/jetbrains/compose/desktop/application/internal/configureHotReload.kt#L20)
checks target eligibility and an opt-out. Neither mechanism implies Rust can
replace arbitrary machine code safely.

* Keep plain `#[component]` and the development feature. Extend
  [`HotReload::apply`](../crates/astra-devtools/src/hot_reload.rs) with a detailed
  result: changed modules/components, rejected edits with source location, and
  a clear distinction between “fix syntax” and “rebuild required”. Keep a simple
  boolean convenience method. A valid save reverting to the compiled default
  must still identify which component needs repainting.
* Record which retained surface rendered each component. Route changes to those
  surfaces, including multiple instances, without hardcoding pane names. Remove
  subscriptions on disposal. Test two panels with identically named functions;
  one edit must leave the other panel's paint count unchanged.
* Measure notification → parse → apply → first presented frame. The 25 ms
  notification batch is only one stage. Expose median and p95 with
  [existing profiler tools](../crates/astra-devtools/src/profiler.rs). Check idle
  wakeups, rejected saves, and rapid valid–invalid–valid edits separately.
* Keep source snapshots, absolute paths and watcher dependencies out of shipping
  builds. Verify both feature configurations in CI. Defer native code swapping
  until ownership, compatibility and rollback have explicit tests.

## Make localization part of layout and preview

Compose [resolves resources](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/components/resources/library/src/commonMain/kotlin/org/jetbrains/compose/resources/ResourceEnvironment.kt#L57)
using ordered locales, theme and density, with an environment override for tests.
Its [string API](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/components/resources/library/src/commonMain/kotlin/org/jetbrains/compose/resources/StringResources.kt#L25)
supports both composable and explicit-environment access. Flutter
[provides directionality alongside localized resources](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/widgets/localizations.dart#L473).

Reuse Astra's [catalog and locale fallback](../submodules/astra-platform/src/i18n.rs)
and [plural/formatting support](../submodules/astra-platform/src/i18n_format.rs).
Provide an overridable environment per host containing locale preferences,
direction, theme, density and a catalog revision. Start with a localized label
that resolves the same message for painting and accessibility. A catalog edit
should remeasure affected labels even when the key stays constant. Add generated
resource accessors and placeholder validation when the first catalog ships.

**Test:** Switch English → French → Arabic while a field is focused. Check
fallback, plurals, long text, start/end padding, focus order and clipping. Keep
code panes explicitly LTR where appropriate. Test mixed-script shaping separately:
setting a layout direction alone cannot validate glyph order or caret movement.
Extend the existing [reload and i18n test](../crates/astra/tests/live_i18n.rs).

## Desktop widgets worth completing

**Lazy rows.** Flutter's [sliver delegate](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/widgets/scroll_delegate.dart#L357)
supports mapping keys back to indices. Compose's [code viewer](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/examples/codeviewer/shared/src/org/jetbrains/codeviewer/ui/editor/EditorView.kt#L79)
shares state between the scrollbar and the lazy list. Astra already computes a
[visible range](../crates/astra/src/scroll.rs), but `LazyColumn::into_node`
emits a descriptor with no row children. Add a keyed row builder using the
existing range. For 100,000 fixed-height records, count actual built rows,
hit targets and retained objects after a full scroll. Bound them by viewport,
overscan and explicitly pinned rows. Preserve the top key and intra-row offset
on insertion above the viewport. Verify offscreen items remain reachable by
keyboard and accessibility actions.

**Split panes.** Compose's experimental [splitter API](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/components/SplitPane/library/src/commonMain/kotlin/org/jetbrains/compose/splitpane/SplitPaneDSL.kt#L57)
separates the measured divider from an overlaid drag handle and accounts for
RTL movement. Astra's [SplitPane](../submodules/astra-widgets/src/layout_widgets.rs)
currently emits a leaf. Give it two real child builders, minimum extents, a
visible divider and a separately sized hit target. Keep magnetic detents and
product-specific dock policy in shared design engines. Test drag cancellation,
keyboard resizing, RTL, 85–135% UI zoom and zero space consumed by the overlay.

**Accessible actions.** Flutter's [action dispatcher](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter/lib/src/widgets/actions.dart#L636)
checks whether a command is enabled in context. Astra already has
[shortcut descriptors](../submodules/astra-widgets/src/shortcuts.rs) and a
[focus tree](../crates/astra/src/hit_test.rs). Route pointer, keyboard and
accessibility activation through the same enabled action. Let a clickable
container expose an explicit role, label and state; `semantics_role_for` otherwise
classifies many custom controls as groups. Test disabled, selected, clipped and
modal controls, including focus return when a dialog closes.

## One harness for developer previews and regression tests

Flutter's [widget tester](https://github.com/flutter/flutter/blob/0d79124d4a3/packages/flutter_test/lib/src/widget_tester.dart#L592)
can advance a frame by a chosen duration and phase. Compose's [benchmark scene](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/benchmarks/multiplatform/compose-scene-api/src/commonMain/kotlin/BenchmarkComposeScene.kt)
exposes content, timestamped rendering and teardown. The local [legacy preview annotation](https://github.com/JetBrains/compose-multiplatform/blob/68f7214b0a/components/ui-tooling-preview/library/src/commonMain/kotlin/org/jetbrains/compose/ui/tooling/preview/Preview.kt#L30)
is deprecated; its viewport and locale parameters are still useful design inputs.

Build a small test scene around `DeclarativeHost` with explicit constraints,
environment, controllable time and input. Return hit targets, semantics, display
commands and frame counters from the same frame. Start with the two-label probe;
then preview a list/detail transition at compact and wide widths in both themes.
Use bounded frame stepping for animations so a blinking caret cannot hang a test.

For desktop pixels, reuse [WGPU readback test techniques](../crates/astra-render-wgpu/src/renderer/glass/tests.rs)
with pinned fonts and scale. The [software renderer](../crates/astra-render-software/src/lib.rs)
uses 5×7 text and opaque backdrop substitutions. It can validate its own profile;
it cannot establish desktop text or glass parity. Record unavailable GPU tests
as skipped, and keep native IME, window chrome and screen-reader checks separate.
