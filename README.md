# Astra UI

A declarative, reactive, retained-mode cross-platform Rust UI framework spanning desktop, mobile, web, and `#![no_std]` embedded devices.

## 60-Second Mental Model

Astra UI is designed so you only need **three concepts** to build an app:

1. **State (`Signal`, `Memo`, `Store`)** — changes notify only the exact consumers reading them.
2. **View (`col!`, `row!`, `text`, `button`, …)** — ordinary Rust functions returning declarative widget trees.
3. **Automatic Incremental Frames** — Astra tracks dirtiness independently across style, layout, paint, and GPU compositing, so a blinking caret never repaints your whole editor and an idle app uses zero CPU wakeups.

> **Progressive disclosure:** Start with `use astra::prelude::*;` for 90% of apps (`Color` is the clear default, with `impl Into<Color>` accepting `[f32; 4]`, `[f32; 3]`, `[u8; 3]`, tuples, or `ColorRgba`). Drop down into individual subsystem crates—or disable `default-features` and enable only the domain widget features you need—when optimizing binary size or building custom render backends, shaders, embedded `#![no_std]` drivers, or devtools.

## Quick Start

Open a real GPU window:

```sh
cargo run -p astra-app --example quick_app            # 20-line live counter window
cargo run -p astra-app --example interactive_showcase # Buttons, switches, sliders, progress
cargo run -p astra-app --example hello_astra          # Same, using col!/row!/txt! and *_bind helpers
cargo run -p astra-app --example banking_nav          # Direct-manipulation NavStack transitions
cargo run -p astra-app --example rich_surfaces        # Oklab conic gradients, squircles, film grain
```

A complete app is a `build` closure returning a `View`, passed to `run_app`:

```rust,no_run
use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let count = signal(0_i32);                      // Copy handle: no &runtime, no .clone()
    let doubled = memo(move || count.get() * 2);    // derived, recomputed only when count changes

    run_app(AppConfig::default().title("Counter").size(360.0, 200.0), move || {
        col![16.0;
            txt!("Count: {} (doubled: {})", count.get(), doubled.get()).font_size(20.0),
            row![10.0;
                button(" - ").on_click(move || count.update(|n| *n -= 1)),
                button(" + ").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
            ],
        ]
        .pad(24.0)
    });
}
```

### Headless and other targets

```sh
cargo run -p astra --example counter          # Headless frame-stats walkthrough (no window)
cargo run -p astra --example settings_panel   # Headless: state, springs, Liquid Glass tiers
cargo run -p astra-ide-demo -- .              # Native IDE demo (Cmd+P, Cmd+G, Cmd+S, Cmd+J)
cargo run -p astra-render-software --example embedded_clock  # #![no_std] partial SPI refresh demo
```

The `astra` crate examples render headlessly and print frame statistics — they are useful for
understanding the pipeline, not for seeing a UI. Use the `astra-app` examples above for a window.

## Domain Widget Suites (Opt-In Cargo Features)

`astra` ships with `default = ["full"]` so everything works out of the box, while all 24 domain widget suites are gated behind opt-in Cargo features for lean builds (`default-features = false`):

```toml
# Minimal core widgets only:
astra = { path = "crates/astra", default-features = false }

# Or pick only the domain suites your app needs:
astra = { path = "crates/astra", default-features = false, features = ["spreadsheet", "trading"] }
```

| Feature | Scope | Live Demo (`cargo run -p astra-app --example <name>`) |
| --- | --- | --- |
| `classics` | HyperCard stacks, Morphic halos, ZUI, Pie menus, Patch graph, Tangle reactive docs | `demo_classics_flash` |
| `whiteboard` | Infinite canvas, rough shapes, freehand ink, connectors, snap guides | `demo_whiteboard` |
| `porting` | macOS / iOS / Windows / Android platform strategies, keymaps, symbol maps | `demo_system_clock` |
| `knowledge` | Block editor, slash commands, Notion-style DB views, Obsidian graph, math, flashcards | `demo_knowledge_graph` |
| `ai-chat` | Streaming chat, reasoning accordions, tool calls, inline diffs, voice orb, artifact shell | `demo_ai_assistant` |
| `particles` | 2D particle emitters, force fields, glow halos, shockwaves, trails, screen shake | `demo_particles_fx` |
| `creative-studio` | DAW mixer, piano roll, arrangement timeline, Figma inspector/layers, shader nodes, gizmos | `demo_creative_ide` |
| `ide` | Code editor, minimap, LSP completions/hover, problems, Git source control, debugger | `demo_creative_ide` |
| `sci-viz` | Scientific plots, finance charts, geospatial map, blueprint canvas, lab controls | `demo_sci_finance_viz`, `demo_geo_map`, `demo_blueprint_lab` |
| `viewport-3d` | Optional `astra-3d` GPU viewport, orbit camera, gizmo hit-testing | `demo_viewport_3d` |
| `media-fx` | Custom WGSL shaders, SVG/media viewers, HUD overlays | `demo_overlay_shaders_media` |
| `swiftui-compat` | SwiftUI-style navigation, chrome, layout, effects, and state adapters | — |
| `compose-compat` | Jetpack Compose-style layout, gestures, animation, and scoped state adapters | — |
| `spreadsheet` | Formula engine (`SUM`/`AVG`/`IF`), dependency recalc, drag-fill, pivot summary, CSV export | `demo_spreadsheet` |
| `video-nle` | Multi-track timeline, razor split, ripple trim/delete, magnetic snap, color wheels, RGB parade | `demo_video_nle` |
| `terminal` | VT100/ANSI TrueColor cell grid, split-pane tmux multiplexer, Warp command blocks, search | `demo_terminal` |
| `productivity` | 3-pane Mail reader, Week Time-Grid Calendar (overlap lanes + 15m snap), Miller-column Finder + QuickLook | `demo_productivity` |
| `trading` | OHLCV candlesticks (SMA/VWAP + crosshair), L2 DOM ladder, depth chart, order ticket & PnL blotter | `demo_trading` |
| `observability` | Distributed trace waterfall (critical path), CPU flamegraph (zoom/search), structured logs | `demo_observability` |
| `sql-studio` | Interactive ER schema diagram, `EXPLAIN ANALYZE` plan tree, SQL result grid & JSONB inspector | `demo_sql_studio` |
| `network-workbench` | HTTP/gRPC request builder, DNS/TCP/TLS/TTFB timing waterfall, Wireshark hex/ASCII inspector | `demo_network_workbench` |
| `cad-pcb` | Cubic Bezier vector pen (grid/ortho snap, dimension callouts), multi-layer PCB & ratsnest | `demo_cad_pcb` |
| `gantt` | Dependency-linked Gantt timeline (critical path, cascade shift), milestones, capacity heatmap | `demo_gantt` |
| `telemetry` | Multi-channel phosphor sweep waveforms (ECG/SpO2), avionics PFD artificial horizon, radial gauges | `demo_telemetry` |

Additional core demo: `demo_osk_devtools` (on-screen keyboard & frame-budget devtools HUD).

## Guides

- [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) — 5-minute walkthrough from Hello World to springs and Liquid Glass
- [docs/COOKBOOK.md](docs/COOKBOOK.md) — Copy-paste recipes for state, wrapping, clipping, animation, glass, and embedded
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Subsystem boundaries and incremental rendering pipeline
- [docs/PACKAGING.md](docs/PACKAGING.md) — Packaging, bundling, and cross-platform distribution notes
- [docs/TOKEN_EFFICIENCY.md](docs/TOKEN_EFFICIENCY.md) — Blueprint UI compiler and token-efficient declarative patterns
- [docs/FRAMEWORK_LESSONS.md](docs/FRAMEWORK_LESSONS.md) — Architectural lessons and design trade-offs

## Ecosystem Map

### Subsystem Crates (`core/`)

These are independently designed first-party foundation crates under `core/`, referenced by
path. They are tracked directly in this repository (not git submodules), so a plain `git clone`
gets everything, with no `git submodule update` step.

| Crate | Responsibility |
| --- | --- |
| `astra-collections` | Zero-dependency, 100%-safe collection primitives shared across Astra core crates |
| `astra-reactive` | Single-threaded `Signal`, `Memo::new_eq`, `untracked`, `Effect`, `Store`, scoped disposal |
| `astra-style-layout` | SwiftUI-style modifiers, focused CSS cascade, safe `Overflow::Clip`/`TextWrap::Word`/`Ellipsis` defaults, incremental Flex/Grid with relayout boundaries |
| `astra-render` | Retained display lists, per-node `clip_rect`, visibility culling, blur-halo damage, `BackdropMaterial` & `EffectPolicy` |
| `astra-text` | `fontdb` + `rustybuzz` + `swash` shaping, glyph atlas, word/char wrapping & ellipsis truncation |
| `astra-platform` | Window lifecycle, IME, accessibility, gestures (`Tap`/`Drag`/`Pinch`/`Swipe`), i18n/RTL, `SystemPreferences`, chrome, notifications & OS service ports |
| `astra-widgets` | `View` trait, Material 3 form controls, overlays, navigation/scaffolding, `Table`, `DatePicker`, `ColorPicker`, virtualized lists |
| `astra-embedded` | Zero-dep `#![no_std]` LVGL-inspired profile with `DisplayDriver`, rotary encoders, static buffers & partial strip refresh |

### Workspace Crates (`crates/`)

| Crate | Responsibility |
| --- | --- |
| `astra` | Facade, `astra::prelude::*`, `col!`/`row!` macros, beginner-friendly builders & 24 opt-in domain widget suites |
| `astra-app` | Unified desktop/mobile GPU application runner (`run_app`, `AppConfig`) over `wgpu` + 24+ live demos |
| `astra-3d` | Optional safe-Rust 3D math, procedural meshes, and backend-agnostic DisplayList scene renderer (`viewport-3d`) |
| `astra-animation` | Physics springs (`SpringSpec`, 240 Hz RK4), `CubicBezier` easings, `Animatable<T>`, idle-safe `AnimationClock`, Flash-inspired `MovieClip` |
| `astra-image` | Non-blocking image decoding and byte-budget LRU cache |
| `astra-video` | Backend-agnostic video playback contracts, A/V sync clock, non-blocking frame mailbox & reactive player controller |
| `astra-video-native` | OS-native hardware video decoder backends and zero-copy surface handle contracts |
| `astra-macros` | `#[component]` attribute macro |
| `astra-devtools` | `InspectorSnapshot`, `FrameBudget` (60Hz/120Hz percentiles), `DebugOverlays` |
| `astra-render-wgpu` | Hardware-accelerated `wgpu` backend (Metal/Vulkan/DX12/WebGPU) with retained layers, scissor clipping, Dual Kawase blur & Liquid Glass shader |
| `astra-render-metal` | Direct native Metal render backend for Apple platforms (bypasses `wgpu`/`naga` overhead) |
| `astra-render-software` | CPU partial-refresh software backend bridging `astra-render` DisplayLists to `astra-embedded` DisplayDrivers |
| `astra-ide-demo` | Host-agnostic native IDE demo exercising explorer, syntax highlighting, Quick Open, terminal & Liquid Glass |

## Verification

```sh
cargo test -p astra --lib
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
