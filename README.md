# Astra UI

Umbrella workspace coordinating the 5 standalone, pure-Rust Astra UI subsystem repositories:

| Repo | Responsibility |
| --- | --- |
| `astra-reactive` | Fine-grained signals, memos, effects, scoped ownership & deterministic disposal |
| `astra-style-layout` | SwiftUI-style modifiers, focused CSS cascade, incremental Flexbox/Grid layout |
| `astra-render` | Retained display lists, paint invalidation, GPU resource pool & `RenderBackend` |
| `astra-platform` | Window lifecycle, input/IME, accessibility semantics & focus management |
| `astra-widgets` | `View` trait, core controls, navigation & O(1) virtualized lists/data grids |

Plus workspace crates:
- `crates/astra-macros` — `#[component]` attribute macro
- `crates/astra-devtools` — live frame/invalidation/layout/paint profiler
- `crates/astra` — ergonomic `astra::prelude::*` facade and 7-stage incremental `FramePipeline`

## Quick Start

```sh
cargo run --example counter
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
