# Changelog

## Unreleased
### Added
- `astra::testing::TestScene` deterministic time stepping: `advance`, `advance_until_idle`, and `advance_until` drive a caller-held animation/timer `world` closure with a fixed `dt`, re-render through the real layout/paint path, and hard-cap iterations so a running animation (spring, tween, caret blink, timer) can never hang a headless test.

## 0.1.0 - 2026-12-21
- Initial Astra UI Cargo workspace: the `crates/` facade and tooling (`astra`, `astra-animation`, `astra-image`, `astra-macros`, `astra-devtools`, render backends, `astra-app`, `astra-ide-demo`) plus seven path-referenced subsystem crates vendored under `submodules/` (`astra-reactive`, `astra-style-layout`, `astra-render`, `astra-text`, `astra-platform`, `astra-widgets`, `astra-embedded`). These are tracked directly in the repository, not git submodules.
