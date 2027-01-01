# Astra UI Cookbook

Short copy-paste recipes for the most common tasks.

## 1. Stop Downstream State Propagation (`memo`)

`memo` only notifies subscribers when its result actually changes, so clamping or
rounding a value won't re-run downstream work once it settles:

```rust
use astra::prelude::*;

let raw = signal(10_i32);
let clamped = memo(move || raw.get().clamp(0, 100));

raw.set(120);
assert_eq!(clamped.get(), 100); // subscribers notified

raw.set(150);
assert_eq!(clamped.get(), 100); // unchanged -> subscribers skipped
```

## 2. Wrap Paragraphs & Truncate Single Lines

```rust
use astra_text::{FontStyle, ParagraphOptions, TextEngine, TextOverflow, TextWrap};

let mut engine = TextEngine::new();
let wrapped = engine.layout_paragraph(
    "Long chat message that resizes its card smoothly.",
    FontStyle::Sans,
    12.0,
    ParagraphOptions {
        max_width: 180.0,
        wrap: TextWrap::Word,
        overflow: TextOverflow::Ellipsis,
        ..ParagraphOptions::default()
    },
);

let single_line = engine.layout_paragraph(
    "very/deep/nested/filename.rs",
    FontStyle::Sans,
    12.0,
    ParagraphOptions {
        max_width: 140.0,
        wrap: TextWrap::None,
        overflow: TextOverflow::Ellipsis,
        max_lines: Some(1),
        ..ParagraphOptions::default()
    },
);
```

## 3. Clip Overlays & Skip Offscreen Updates

```rust
use astra::render::{LayerId, Rect, RenderTree};

let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
let editor_clip = Rect::new(240.0, 72.0, 700.0, 500.0);
let mut tree = RenderTree::new();

tree.insert_on_layer(100, LayerId::OVERLAY, Rect::new(300.0, 120.0, 2.0, 18.0), None);
tree.set_clip_rect(100, Some(editor_clip));

if !tree.is_node_visible(100, viewport) {
    // Stop this node's blink or animation timer until it becomes visible again.
}
```

## 4. Spring Motion & Curves

```rust
use astra::prelude::*;
use astra::animation::{Animatable, CubicBezier, SpringSpec, TweenSpec};

let mut opacity = Animatable::new(0.0_f32);
opacity.animate_with_tween(1.0, TweenSpec::new(0.25, CubicBezier::FAST_OUT_SLOW_IN));

let mut offset = Animatable::new(40.0_f32);
offset.animate_to(0.0, SpringSpec::SNAPPY);
```

## 5. Tiered Liquid Glass with Per-Surface Override

```rust
use astra::render::{BackdropMaterial, ColorRgba, EffectPolicy, EffectQuality};

let glass = BackdropMaterial::LiquidGlass {
    tint: ColorRgba { r: 0.99, g: 0.995, b: 1.0, a: 0.62 },
    blur_radius: 18.0,
    refraction: 14.0,
    dispersion: 1.6,
    rim_light: 0.72,
    thickness: 22.0,
    saturation: 1.28,
};

// Respect global user/OS setting:
let normal = glass.resolve_for(EffectQuality::Balanced, EffectPolicy::FollowGlobal);
// Force one hero surface to stay Ultra even in battery saver:
let hero = glass.resolve_for(EffectQuality::Opaque, EffectPolicy::Force(EffectQuality::Ultra));
```

## 6. Simulate partial refresh for an embedded display

```sh
cargo run -p astra-render-software --example embedded_clock
```

This host example uses `std` and a `MemoryDisplayDriver`. It reports how many bytes
a full refresh and a clock tick would transfer. For a `no_std` device, depend on
`astra-embedded` with `default-features = false` and implement `DisplayDriver` for
the display bus. The software backend draws opaque surfaces without a blur pass.

## 7. Test a Retained Component Without a Window

```rust
use astra::prelude::*;
use astra::testing::TestScene;

let mut scene = TestScene::new(Constraints { max_width: 320., max_height: 80. });
scene.render(button("Save").on_click_id("save"));
let repeat = scene.render(button("Save").on_click_id("save"));
assert_eq!(repeat.profile.layouts_recomputed, 0);
assert_eq!(repeat.profile.nodes_repainted, 0);
assert_eq!(scene.click_action("save").unwrap().action.as_deref(), Some("save"));
```

Snapshots contain display commands, hit targets, semantics, focus and frame
counters from the same render. Use `scene.dispatch(UiEvent::...)` for keyboard,
scroll and text input. `scene.resize(...)` refreshes the retained view without
rebuilding it. Domain actions are returned, not executed by the harness.
Load pinned fonts through `scene.host.text_engine` for deterministic shaping tests;
the default uses installed fonts with a bundled fallback. Native IME, screen-reader
and GPU pixel tests remain separate.

## 8. Display Actionable Reload Results

With `hot-reload` and a `HotReload` guard installed, call this from the UI wake
handler **instead of** `HotReload::apply()`. Both calls consume pending edits.

```rust,ignore
// Requires the `hot-reload` feature: `astra = { ..., features = ["hot-reload"] }`.
use astra::devtools::HotReload;

let report = HotReload::apply_report();
for rejection in &report.rejected {
    eprintln!("{}: {}", rejection.path.display(), rejection.issue);
}
for update in &report.updated {
    println!("{}: {}", update.path.display(), update.components.join(", "));
}
// Rebuild affected views when report.changed() is true.
```

The typed `ReloadIssue` distinguishes invalid source, rebuild-required edits and
unavailable files. Reports include changed component names even when a save
reverts to compiled defaults. Rejected modules keep their last working values.
`apply_duration` measures UI-thread application only—not parsing or presentation.

## 9. Preserve Control Identity When Rows Move

```rust
use astra::prelude::*;
use astra::host::DeclarativeHost;

fn fields(ids: &[&str]) -> impl View {
    let mut list = vstack(8.);
    for id in ids {
        list = list.push(text_field(*id).key(*id));
    }
    list
}

let mut host = DeclarativeHost::default();
let bounds = Constraints { max_width: 320., max_height: 200. };
host.reconcile(fields(&["email", "name"]), bounds);
host.reconcile(fields(&["name", "phone", "email"]), bounds);
```

`email` and `name` keep their control IDs, drafts, selection, undo history and
pending IME text. `phone` starts a new lifetime. Removing a control releases its
state and bindings and cancels its focus/drag. Scroll containers can also use keys.

Keys are unique **among siblings**, not globally. Use domain IDs, never translated
labels, row indices or hot-reload slots. Changing the parent, key, control kind,
`field_id` or `scroll_id` starts a new lifetime. Unkeyed siblings keep positional
identity; key any conditional sibling that must survive insertion before it.
`.field_id(...)` remains a host-wide lookup name, not a replacement for domain keys.
Use `reconcile`; explicit `mount` rebuilds and only restores compatible named state.

Keyed runtime data changes no longer require full remounts. Structural **Rust
source** edits still require recompilation; this does not add machine-code swapping.

## 10. Localize a Host and Support RTL Layout

```rust
use astra::prelude::*;
use astra::host::DeclarativeHost;
use astra::platform::{Locale, StringCatalog};
use astra::resources::{tr, SharedCatalog};

let mut catalog = StringCatalog::new(Locale::parse("en").unwrap());
catalog.insert(Locale::parse("en").unwrap(), "mail.inbox", "Inbox");
catalog.insert(Locale::parse("ar").unwrap(), "mail.inbox", "البريد الوارد");

let mut host = DeclarativeHost::default();
host.set_catalog(SharedCatalog::new(catalog));
host.set_locale(Locale::parse("ar").unwrap());

// Add children first, then apply directional modifiers.
let view = hstack(8.)
    .push(tr("mail.inbox", "Inbox"))
    .push(text("fn main() {}").ltr())
    .pad_start(16.);
host.reconcile(view, Constraints { max_width: 400., max_height: 60. });
```

`tr(...)` and `.resource_key(...)` resolve against each host's `ResourceEnv`
and update painting and accessibility semantics together. Use `.pad_start(...)` /
`.pad_end(...)` for directional spacing and `.ltr()` to keep code panes
left-to-right inside an RTL host. With `hot-reload`, call
`host.watch_json_locale(locale, path, wake)` and `host.poll_catalog_watchers()`
to reload JSON locale files live while preserving the last valid catalog on errors.

## 11. Virtualize Large Lists with Keyed Lazy Builders

```rust
use astra::prelude::*;
use astra::host::DeclarativeHost;
use astra::widgets::LazyListController;

let keys: Vec<String> = (0..100_000).map(|i| format!("row-{i}")).collect();
let mut ctrl = LazyListController::new("feed");
ctrl.set_offset(50_000. * 32.);

let mut host = DeclarativeHost::default();
let list = lazy_column(320., 160., keys.len(), 32.)
    .overscan(2)
    .items_keyed(
        &mut ctrl,
        |i| keys[i].clone(),
        |k| k.strip_prefix("row-")?.parse().ok(),
        |i| text(format!("Row {i}")).size(300., 32.),
    );
host.reconcile(list, Constraints { max_width: 320., max_height: 160. });
```

Only visible rows, overscan, `ctrl.pinned_keys`, and `ctrl.focused_index` are
built and retained. Prepending or removing items above the viewport preserves
the anchored top key and intra-row offset. After wheel or trackpad scrolls,
call `host.sync_lazy_controller(&mut ctrl)` before the next rebuild; use
`ctrl.handle_key(...)` for keyboard navigation and
`host.dispatch_accessibility_action(id, AccessibilityAction::ScrollToIndex(i))`
for assistive-technology scrolling.

## 12. Resizable Split Pane

```rust
use astra::prelude::*;
use astra::testing::TestScene;
use astra::widgets::{hsplit, DividerStyle};

// Persist the latest ratio however you like; here a signal captures each change.
let mut scene = TestScene::new(Constraints { max_width: 960., max_height: 600. });

// Children first, configuration chained after.
let snap = scene.render(
    hsplit(
        col![8.0; text("Files"), text("src/main.rs")],
        col![8.0; text("Editor"), text("fn main() {}")],
    )
    .ratio(0.33)
    .min_extents(160., 240.)
    .divider(DividerStyle { thickness: 1.0, handle: 8.0 })
    .on_resize_id("layout.split")
    .fill_max_size(),
);

// The two panes always sum to the full width; the divider is an overlay.
assert_eq!(snap.profile.nodes_repainted > 0, true);
```

Pass both panes to `hsplit(leading, trailing)` by value. `vsplit(top, bottom)`
is the vertical form, and `split_pane(orientation, leading, trailing)` chooses
the axis at runtime. `.ratio(..)` defaults to `0.5` and is clamped by `.min_extents(..)`
at layout time; the drawn divider stays `thickness` wide while the pointer hit target
is the larger `handle` width and consumes no layout space.

Drag the divider to resize, use the arrow keys (`Home`/`End` jump to the bounds)
when it is focused, and press `Escape` mid-drag to restore the pre-drag ratio.
Horizontal movement mirrors under RTL. When `on_resize_id` is set, the action fires
live on every drag-move frame whose clamped ratio changes (not only on release), so a
persistence handler observes each distinct ratio; unchanged or clamp-pinned frames emit
nothing and do no layout or paint work.

## 13. A Custom Accessible Clickable Control

Any `container(..)` can become a real, accessible control. Declare `.role(..)` so screen
readers announce it as a button instead of a generic group, `.a11y_label(..)` to give it a
clear name, and drive `.disabled(..)` from your state. The same enabled-aware command backs
every input path: a pointer press, `Enter`/`Space` while focused, and an assistive-technology
press all resolve the one `on_click` action, and `.disabled(true)` makes the control inert to
all three (and skipped by `Tab`) while still announcing `disabled` to assistive tech.

```rust
use astra::prelude::*;
use astra::events::KeyMods;
use astra::platform::{AccessibilityAction, SemanticsRole};
use astra::testing::TestScene;

let is_busy = signal(false);

let toggle = container(text("Grid"))
    .on_click(|| { /* flip your view mode here */ })
    .on_click_id("toggle_grid") // headless tests resolve this action id
    .role(SemanticsRoleTag::Button)
    .a11y_label("Toggle grid view")
    .disabled(is_busy.get())
    .size(140., 40.);

let mut scene = TestScene::new(Constraints { max_width: 320., max_height: 80. });
let snap = scene.render(toggle);

// Announced as a Button with the accessible name, not a Group.
let node = snap
    .get_by_role_and_label(SemanticsRole::Button, "Toggle grid view")
    .expect("accessible button");
assert!(!node.state.disabled);

// Pointer, Enter/Space, and a11y press all resolve the same action.
assert_eq!(scene.click_action("toggle_grid").unwrap().action.as_deref(), Some("toggle_grid"));
scene.host.dispatch_accessibility_action(node.id, AccessibilityAction::Focus);
assert_eq!(scene.dispatch(UiEvent::KeyDown {
    key: "Enter".into(),
    mods: KeyMods::default(),
}).action.as_deref(), Some("toggle_grid"));
assert_eq!(
    scene.host.dispatch_accessibility_action(node.id, AccessibilityAction::Press).action.as_deref(),
    Some("toggle_grid"),
);
```

`SemanticsRoleTag::{Button, Checkbox, Switch, Slider, Link, ListItem}` are interactive, so
declaring one of them also makes a custom container keyboard- and assistive-technology-focusable.
Decorative roles (`Group`, `Text`, `List`) stay non-focusable. `.disabled(true)` and
`.enabled(false)` are equivalent. `.selected(true)` sets `SemanticsState.selected`
for tabs and other selectable items. Checkboxes and switches expose `SemanticsState.checked`.

## 14. Test an Animation Deterministically

You own the `Animatable`; the scene feeds it a fixed `dt` and re-renders. Each step is the
exact `Duration` you pass (no wall-clock read), so runs are byte-for-byte reproducible, and a
hard cap means a running animation can never hang the test.

```rust
use astra::prelude::*;
use astra::testing::TestScene;
use astra::animation::{Animatable, SpringSpec};
use std::time::Duration;

let mut scene = TestScene::new(Constraints { max_width: 240., max_height: 80. });
scene.render(text("0").size(120., 40.));

let mut offset = Animatable::new(40.0_f32);
offset.animate_to(0.0, SpringSpec::SNAPPY);

// Fixed 1/60 s steps, hard 2 s cap: the loop stops the moment the world reports idle.
let settled = scene.advance_until_idle(
    Duration::from_nanos(16_666_667),
    Duration::from_secs(2),
    |dt| offset.tick(dt.as_secs_f32()),
);
assert!(settled);                    // reached its target within the cap
assert!(offset.get().abs() < 0.01);  // rests at 0

// Once idle, stepping again reuses the cached layout and paint.
let frame = scene.advance(
    Duration::from_nanos(16_666_667),
    |dt| offset.tick(dt.as_secs_f32()),
);
assert_eq!(frame.profile.nodes_repainted, 0);
assert_eq!(frame.profile.layouts_recomputed, 0);
```

The `world` closure returns `true` while anything still animates and `false` when idle; OR the
`is_running()` flags when you drive several animatables. The step is caller-chosen and fixed
within a run: ~1/60 s suits springs, while a blinking caret or a slow timer can take much larger
steps so a few iterations cover seconds of virtual time. Use
`advance_until(step, max, predicate, world)` when you want to stop on a frame condition (for
example `frame.profile.nodes_repainted == 0`) rather than on idleness.

## Preview a view across themes and locales

`PreviewMatrix` renders one view-producing closure across a typed matrix of environments
(theme, locale, viewport size) and hands back one `SceneSnapshot` per cell. Each cell renders
on its own fresh host, so a cell is a clean function of `(view, env)`: no edit buffers, focus,
or scroll state leak between cells. The same matrix doubles as a developer preview and as a
regression harness through cross-cell assertions.

`cartesian` expands row-major (themes, then locales, then sizes), so the cell order is fixed and
testable. RTL comes entirely from the locale chain: an `ar-SA` cell mirrors layout because the
existing i18n machinery flips direction, not because the matrix reimplements it.

```rust
use astra::prelude::*;
use astra::resources::{tr, SharedCatalog};
use astra::testing::{PreviewCellsExt, PreviewMatrix, ThemeVariant};
use astra::platform::{Locale, StringCatalog};

// A small catalog with the same key resolved in English and Arabic.
let en = Locale::parse("en").unwrap();
let ar = Locale::parse("ar").unwrap();
let mut strings = StringCatalog::new(en.clone());
strings.insert(en, "nav.title", "Inbox");
strings.insert(ar, "nav.title", "البريد الوارد");
let catalog = SharedCatalog::new(strings);

// 2 themes x 2 locales x 1 size = 4 cells, in row-major order.
let cells = PreviewMatrix::cartesian(
    &[ThemeVariant::Dark, ThemeVariant::Light],
    &[Locale::parse("en-US").unwrap(), Locale::parse("ar-SA").unwrap()],
    &[(360.0, 120.0)],
)
.with_catalog(catalog)
.render(|| tr("nav.title", "Fallback").size(200., 28.));

assert_eq!(cells.len(), 4);

// Every English cell shows the localized title; a cross-cell check names the
// offending cell's `env.label()` (for example `dark/en-US/360x120`) if it fails.
let english: Vec<_> = cells
    .iter()
    .filter(|c| c.env.locales.first().map(|l| l.language.as_str()) == Some("en"))
    .cloned()
    .collect();
english.assert_label_in_every_cell("Inbox");

// No text run overflows its viewport in any of the four cells.
cells.assert_no_text_clipped();
```

`PreviewEnv` also builds single cells directly: `PreviewEnv::dark().locale("ar").size(360., 120.)`
for an explicit list, or `.rtl()` / `.ltr()` to force direction regardless of locale. Reach for
`assert_every(what, check)` as the general escape hatch (focus order, element counts) when the
built-in label and clip probes are not enough.

## 12. Golden-Image Assertion From a `TestScene` Snapshot (software, GPU-free)

Render a view headlessly, capture its `display_list` to an RGBA buffer with
`astra_render_software::capture`, and assert it against a committed software golden. Capture is
byte-stable for identical input, so `pixel_hash()` is a reproducible key and `diff(..)` yields a
structured, actionable `PixelDiff`. This is the **software profile** (schematic 5×7 text, opaque
backdrops); it validates the software renderer's own output, not desktop-GPU text or glass parity.

```rust
use astra::prelude::*;
use astra::testing::TestScene;
use astra_render_software::{assert_golden, capture};

// 1. Render a small view with the day-to-day API, headless (no window, no GPU).
let mut scene = TestScene::new(Constraints { max_width: 160., max_height: 48. });
let snap = scene.render(col![txt!("Save").size(120., 24.)]);

// 2. Capture the frame's display list to a deterministic RGBA8 canvas.
let bg = [14, 17, 23, 255];
let canvas = capture(&snap.display_list, 160, 48, 1.0, bg);

// 3. A re-capture of the same input is byte-identical: the pixel hash is a stable golden key.
let golden = capture(&snap.display_list, 160, 48, 1.0, bg);
assert_eq!(canvas.pixel_hash(), golden.pixel_hash());

// 4. Diff with a per-channel tolerance; on failure `PixelDiff::summary()` names the first
//    mismatching pixel and the max channel delta, so the assertion message is actionable.
assert_golden(&canvas, &golden, 0).unwrap_or_else(|diff| panic!("{}", diff.summary()));

// Export for visual inspection: PPM is always available and dependency-free.
let ppm = canvas.to_ppm();
assert!(ppm.starts_with(b"P6\n160 48\n255\n"));
```

Regenerating a file golden is a deliberate, opt-in step (never automatic): a test calls
`astra_render_software::maybe_update_golden(path, &canvas)`, which writes the file **only** under
`ASTRA_UPDATE_GOLDENS=1 cargo test` and is a no-op otherwise. PNG export is available behind the
crate's default-off `png` feature (`canvas.to_png()`).

The GPU path mirrors this with the same types: `astra_render_software::RgbaCanvas` comes back from
`astra_render_wgpu::readback_rgba(&gpu, w, h, draw)`, so `diff`/`pixel_hash`/`to_ppm` work
identically on GPU output. That snippet needs a live adapter, so it is not run here:

```rust,ignore
// requires a GPU adapter; see crates/astra-render-wgpu/src/renderer/glass/tests.rs
let canvas = astra_render_wgpu::readback_rgba(&gpu, 256, 128, |encoder, view| {
    // record a render pass that writes `view`
});
```

## 15. Serializable Dock Layout

A `DockLayout<T>` is a tiling pane grid whose panes each hold tabs. It is a plain serializable
value: encode it to JSON, store it, and restore it later with an identical tree, ratios, active
tabs, and `next_id`. The `dock(&layout, content)` builder renders a borrowed layout into a tab bar
per pane over the active tab's body; `dock_titled` is the `T: Display` shorthand.

```rust
use astra::prelude::*;
use astra::testing::TestScene;

// 1. Build a model: one pane with two tabs, then split one tab into its own pane.
let (mut layout, _root) =
    DockLayout::new(vec!["readme.md".to_string(), "main.rs".to_string()]);
layout.split_with_tab(&"main.rs".to_string(), SplitAxis::Horizontal);

// 2. Render it. `content(&tab)` builds the active tab's body; `.titles(..)` names each tab.
let mut scene = TestScene::new(Constraints { max_width: 800., max_height: 480. });
let snap = scene.render(
    dock(&layout, |tab: &String| text(tab.clone()))
        .titles(|t| t.clone())
        .size(800., 480.),
);
assert_eq!(snap.profile.nodes_repainted > 0, true);

// 3. Serialize and restore: the decoded layout equals the original.
let json = serde_json::to_string(&layout).expect("encode");
let restored: DockLayout<String> = serde_json::from_str(&json).expect("decode");
assert_eq!(restored, layout);
```

The dock never mutates its own model. Tab click/close, divider resize, and tab drag each return a
caller action built from `command_prefix` (default `"dock"`):

- `dock:activate:{pane}:{key}` and `dock:close:{pane}:{key}` flow through the unified command path
  (pointer, `Enter`/`Space`, and `AccessibilityAction::Press` all resolve the same id).
- `dock:resize:{boundary}` fires live while a divider is dragged (reusing the split-pane drag,
  keyboard, and a11y machinery); map it to `layout.resize(pane, ratio)`.
- `dock:movetab:{src}:{key}->{dst}#{index}` (reorder/move) and
  `dock:splittab:{src}:{key}@{pane}:{h|v}` (edge-dock) come from a tab drag or the keyboard; map
  them to `layout.move_tab(..)` / `layout.split_with_tab(..)`.

A focused tab is also keyboard-driveable (all gated behind `Ctrl`/`Cmd`): `Ctrl+Arrow` reorders
within the pane, `Ctrl+Shift+Arrow` moves it to the adjacent pane, and `Ctrl+Alt+Arrow` splits it
out to a pane edge (left/right → side-by-side, up/down → stacked) — the keyboard equivalent of
dragging a tab to an edge. The split-out only fires when the tab's pane has two or more tabs.
Screen readers announce each tab as a `Tab` inside a `TabList`, with the active tab `selected`.

Your update function applies these to the owned `DockLayout` and re-renders, keeping product policy
in the app. An unchanged dock re-renders with zero layout and zero paint work.

## 16. Typeset a LaTeX formula

Enable `math` on `astra` (also included in `knowledge` and `full`). The window runner forwards the same feature. Run `cargo run -p astra-app --example demo_oxitex` to edit the quadratic formula, series, integral, matrix and cases examples.

```rust,no_run
use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let source = signal(r"\frac{x_i^2}{\sqrt{1+\alpha}}".to_owned());
    run_app(AppConfig::default().title("Formula preview"), move || {
        col![16.0;
            text_field_bind("LaTeX source", source).mono().fill_width(),
            math(source.get()).font_size(28.0),
        ].pad(24.0)
    });
}
```

`math` accepts one [OxiTeX](https://github.com/CliftonZG/OxiTeX) expression. Single dollar signs and `\(…\)` select inline style. Bare formulas, `$$…$$` and `\[…\]` use display style. Override the choice with `.inline()` or `.display()`. A formula scales to fit a narrower parent as a single unit. Use `.foreground(...)` for the default ink and `.a11y_label(...)` to replace its generated English reading.

```rust
use astra::prelude::*;

let formula = math(r"\sum_{i=1}^n i").inline().font_size(18.0);
assert!(formula.layout().is_ok());
let row = row![6.0; txt!("Total:"), formula].align_items(CrossAlign::Center);
assert!(math(r"\frac{x}").layout().is_err());
```

Incomplete or unsupported input displays as source. Call `.layout()` for the error and `.span()` for its UTF-8 byte range when available. The block editor typesets math in live preview and WYSIWYG; source mode preserves the original text. Document-level LaTeX, package loading and equation tags are outside the supported subset.

For a custom parser, use `astra::math::oxitex` and pass the resulting nodes to `astra::math::renderer::layout_nodes`. `astra::math::paint_layout` draws that layout in a `DrawCtx`. [OxiTeX Render](https://github.com/CliftonZG/OxiTeX-Render) also exports SVG independently. When distributing the bundled STIX Two Math font, include the notice in `astra::math::renderer::MATH_FONT_LICENSE`.
