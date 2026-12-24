# Astra UI

A declarative, reactive, retained-mode cross-platform Rust UI framework spanning desktop, mobile, web, and `#![no_std]` embedded devices.

## 60-Second Mental Model

Astra UI is designed so you only need **three concepts** to build an app:

1. **State (`Signal`, `Memo`, `Store`)** — changes notify only the exact consumers reading them.
2. **View (`col!`, `row!`, `text`, `button`, …)** — ordinary Rust functions returning declarative widget trees.
3. **Automatic Incremental Frames** — Astra tracks dirtiness independently across style, layout, paint, and GPU compositing, so a blinking caret never repaints your whole editor and an idle app uses zero CPU wakeups.

> **Progressive disclosure:** Start with `use astra::prelude::*;` for 90% of apps. Drop down into individual subsystem crates only when you need custom render backends, shaders, embedded `#![no_std]` drivers, or devtools.

## Quick Start

Open a real GPU window:

```sh
cargo run -p astra-app --example quick_app            # 20-line live counter window
cargo run -p astra-app --example interactive_showcase # Buttons, switches, sliders, progress
cargo run -p astra-app --example hello_astra          # Same, using col!/row!/txt! and *_bind helpers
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

## Guides

- [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md) — 5-minute walkthrough from Hello World to springs and Liquid Glass
- [docs/COOKBOOK.md](docs/COOKBOOK.md) — Copy-paste recipes for state, wrapping, clipping, animation, glass, and embedded
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Subsystem boundaries and incremental rendering pipeline

## Ecosystem Map

### Subsystem Crates (`submodules/`)

These are independently designed subsystem crates vendored into the workspace under
`submodules/` and referenced by path. They are tracked directly in this repository —
not git submodules — so a plain `git clone` gets everything, with no `git submodule update` step.

| Crate | Responsibility |
| --- | --- |
| `astra-reactive` | Single-threaded `Signal`, `Memo::new_eq`, `untracked`, `Effect`, `Store`, scoped disposal |
| `astra-style-layout` | SwiftUI-style modifiers, focused CSS cascade, safe `Overflow::Clip`/`TextWrap::Word`/`Ellipsis` defaults, incremental Flex/Grid with relayout boundaries |
| `astra-render` | Retained display lists, per-node `clip_rect`, visibility culling, blur-halo damage, `BackdropMaterial` & `EffectPolicy` |
| `astra-text` | `fontdb` + `rustybuzz` + `swash` shaping, glyph atlas, word/char wrapping & ellipsis truncation |
| `astra-platform` | Window lifecycle, IME, accessibility, gestures (`Tap`/`Drag`/`Pinch`/`Swipe`), i18n/RTL, `SystemPreferences`, chrome & notifications |
| `astra-widgets` | `View` trait, Material 3 form controls, overlays, navigation/scaffolding, `Table`, `DatePicker`, `ColorPicker`, virtualized lists |
| `astra-embedded` | Zero-dep `#![no_std]` LVGL-inspired profile with `DisplayDriver`, rotary encoders, static buffers & partial strip refresh |

### Workspace Crates (`crates/`)

| Crate | Responsibility |
| --- | --- |
| `astra` | Facade, `astra::prelude::*`, `col!`/`row!` macros & beginner-friendly builders |
| `astra-animation` | Physics springs (`SpringSpec`, 240 Hz RK4), `CubicBezier` easings, `Animatable<T>`, idle-safe `AnimationClock` |
| `astra-macros` | `#[component]` attribute macro |
| `astra-devtools` | `InspectorSnapshot`, `FrameBudget` (60Hz/120Hz percentiles), `DebugOverlays` |
| `astra-render-wgpu` | Metal/Vulkan/DX12/WebGPU backend with retained layers, scissor clipping, Dual Kawase blur & Liquid Glass shader |
| `astra-render-software` | CPU partial-refresh renderer targeting `astra-embedded` |
| `astra-ide-demo` | Host-agnostic native IDE demo exercising explorer, syntax highlighting, Quick Open, terminal & Liquid Glass |

## Verification

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
