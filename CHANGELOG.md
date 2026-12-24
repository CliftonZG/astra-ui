# Changelog

## Unreleased
### Added
- `astra::testing::TestScene` deterministic time stepping: `advance`, `advance_until_idle`, and `advance_until` drive a caller-held animation/timer `world` closure with a fixed `dt`, re-render through the real layout/paint path, and hard-cap iterations so a running animation (spring, tween, caret blink, timer) can never hang a headless test.
- Pixel-parity / golden-image API in `astra-render-software`: `capture(&DisplayList, w, h, scale, bg)` renders a display list to a byte-stable `RgbaCanvas`; `RgbaCanvas::diff(&golden, tolerance)` returns a structured `PixelDiff { mismatched, total, max_channel_delta, first_mismatch, tolerance }` with an actionable `summary()`; `assert_golden` and an opt-in `maybe_update_golden` (writes only under `ASTRA_UPDATE_GOLDENS=1`, never auto-overwrites) complete the software golden workflow. PPM export stays always-on and dependency-free; `RgbaCanvas::to_png` is gated behind a new default-off `png` feature (reuses the already-locked `image`/`png` crates). The software renderer stays the primary, GPU-free path the CI gate exercises.
- `astra-render-wgpu::readback_rgba(&gpu, w, h, draw)` reads a rendered `Rgba8UnormSrgb` target back into the same `RgbaCanvas`, so `diff`/`pixel_hash`/`to_ppm`/`to_png` work identically on GPU output. It auto-skips cleanly when no adapter is present, so the default gate never needs a GPU.

## 0.1.0 - 2026-12-21
- Initial Astra UI Cargo workspace: the `crates/` facade and tooling (`astra`, `astra-animation`, `astra-image`, `astra-macros`, `astra-devtools`, render backends, `astra-app`, `astra-ide-demo`) plus seven path-referenced subsystem crates vendored under `submodules/` (`astra-reactive`, `astra-style-layout`, `astra-render`, `astra-text`, `astra-platform`, `astra-widgets`, `astra-embedded`). These are tracked directly in the repository, not git submodules.
