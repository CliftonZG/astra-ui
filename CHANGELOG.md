# Changelog

## Unreleased
### Fixed
- Single- and multi-window runners share input routing and retain compatible view state across redraws. Bound fields publish edits before the next build. Disabled controls and modal backgrounds reject edits.
- Signals and memos stay on their owning thread. Scoped storage is released on exit, and effects observe settled values after batching.
- Bounded text wraps and truncates using the same paragraph layout for measurement and painting. Font discovery now includes minimal Linux installations and a bundled public-domain fallback.
- Retained updates invalidate exposed content, removed overlays, changed canvas painters and control state. GPU uploads skip evicted images and reuse unchanged vertex data.
- AccessKit requests are forwarded to the window. Native devtools measure frame submission time and can capture the actual wgpu surface when readback is supported.
- Restored Linux lint and documentation builds, hot-reload test imports, target-specific startup and the locked workspace build. The runner uses the lean facade by default; its examples enable all suites.

### Integration notes
- Custom backends matching every `DrawCommand` must handle `GlyphRun`. Its glyph IDs refer to the supplied font and baseline positions in logical pixels. `WidgetKind::Math` carries the source and `ViewModifier::inline_math` selects compact typesetting.
- Keep `CxSignal` and `CxMemo` on the UI thread. Send worker results through a channel and call `astra_app::wake()`.
- Build raw canvases with `Canvas::new` so their callback registration stays with the view. Direct `Canvas` struct literals need updating. For visible overflow on a stack, grid or container, use `.overflow_visible()`.
- Custom renderer integrations constructing `FrameContext` should pass `damage: None` for a full presentation. Use `LayoutNode::leaf` or the container constructors to initialize the new `constrain_auto_width` field.

### Added
- `math(source)` typesets OxiTeX formulas in Astra with the optional `math` feature, also included in `knowledge` and `full`. Inline math, display blocks and the existing canvas preview now use the same renderer. Try `cargo run -p astra-app --example demo_oxitex` for editable examples and parse diagnostics.
- Dock accessibility and keyboard edge-dock (P5.1): dock tabs now expose the dedicated `Tab`/`TabList` semantics roles (previously `ListItem`/`List`) so screen readers announce a real tab list with the active tab `selected`; interaction is unchanged. A focused tab gains `Ctrl/Cmd+Alt+Arrow` to split out to a pane edge (horizontal for left/right, vertical for up/down) — the keyboard equivalent of dragging a tab to an edge — emitting the same `dock:splittab:{pane}:{key}@{pane}:{h|v}` action a drag would. It only fires for a pane with two or more tabs; `Alt` takes priority over `Shift` (move) when both are held.
- `astra::testing::TestScene` deterministic time stepping: `advance`, `advance_until_idle`, and `advance_until` drive a caller-held animation/timer `world` closure with a fixed `dt`, re-render through the real layout/paint path, and hard-cap iterations so a running animation (spring, tween, caret blink, timer) can never hang a headless test.
- Pixel-parity / golden-image API in `astra-render-software`: `capture(&DisplayList, w, h, scale, bg)` renders a display list to a byte-stable `RgbaCanvas`; `RgbaCanvas::diff(&golden, tolerance)` returns a structured `PixelDiff { mismatched, total, max_channel_delta, first_mismatch, tolerance }` with an actionable `summary()`; `assert_golden` and an opt-in `maybe_update_golden` (writes only under `ASTRA_UPDATE_GOLDENS=1`, never auto-overwrites) complete the software golden workflow. PPM export stays always-on and dependency-free; `RgbaCanvas::to_png` is gated behind a new default-off `png` feature (reuses the already-locked `image`/`png` crates). The software renderer stays the primary, GPU-free path the CI gate exercises.
- `astra-render-wgpu::readback_rgba(&gpu, w, h, draw)` reads a rendered `Rgba8UnormSrgb` target back into the same `RgbaCanvas`, so `diff`/`pixel_hash`/`to_ppm`/`to_png` work identically on GPU output. It auto-skips cleanly when no adapter is present, so the default gate never needs a GPU.

## 0.1.0 - 2026-12-21
- Initial Astra UI Cargo workspace: the `crates/` facade and tooling (`astra`, `astra-animation`, `astra-image`, `astra-macros`, `astra-devtools`, render backends, `astra-app`, `astra-ide-demo`) plus seven path-referenced first-party foundation crates under `core/` (`astra-reactive`, `astra-style-layout`, `astra-render`, `astra-text`, `astra-platform`, `astra-widgets`, `astra-embedded`). These are tracked directly in the repository, not git submodules.
