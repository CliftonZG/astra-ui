# Platforms, Ecosystem Map & Verification

## Platform Setup

Desktop is the primary development target. Mobile, browser, and embedded targets are supported via dedicated adapters:

| Target | Integration |
| --- | --- |
| **Desktop** | `astra-app` creates a `winit` window. Enable its `accesskit` feature to publish native semantics and handle focus, activation, adjustment, and scrolling requests. |
| **Android** | Uses `winit`'s `NativeActivity` integration. In `android_main`, pass the supplied activity to `AppConfig::android_app` before `run_app`. The Android package must provide its own activity entry point. |
| **iOS** | Use an iOS application target and launch on the UI thread. Cross-compiling the example checks the Rust integration; it does not build an app bundle. |
| **Browser** | Build for `wasm32-unknown-unknown` and load the generated module with matching `wasm-bindgen` tooling in a WebGPU-capable secure context. The runner appends a canvas and requests the GPU asynchronously. The browser clipboard is local to the app; native presentation threads and loopback devtools are unavailable. |
| **Embedded** | Disable default features on `astra-embedded` for `no_std`. The desktop facade and `embedded_clock` use `std`. Supply a `DisplayDriver` for real hardware. |

### Fonts & Text Shaping

`TextEngine::new` discovers installed system fonts and falls back to the [public-domain Tuffy face](../core/astra-text/assets/Tuffy-LICENSE.txt) when no system sans face is available. Supply fonts with suitable script coverage via `AppConfig::font` for multilingual applications.

### Headless & Other Targets

```sh
cargo run -p astra --example counter                       # Headless frame-stats walkthrough (no window)
cargo run -p astra --example settings_panel                # Headless: state, springs, Liquid Glass tiers
cargo run -p astra-ide-demo -- .                           # Native IDE demo (Cmd+P, Cmd+G, Cmd+S, Cmd+J)
cargo run -p astra-render-software --example embedded_clock # Host simulation of partial SPI refresh
```

## Ecosystem Map

### Foundation Crates (`core/`)

First-party foundation crates tracked directly in this repository (not git submodules), referenced by path — a plain `git clone` gets everything with no `git submodule update` step.

| Crate | Responsibility |
| --- | --- |
| `astra-collections` | Zero-dependency, 100%-safe collection primitives shared across Astra core crates |
| `astra-reactive` | UI-thread `signal`, `memo`, `effect`, `untrack`, batching, and scoped disposal |
| `astra-style-layout` | SwiftUI-style modifiers, focused CSS cascade, safe `Overflow::Clip`/`TextWrap::Word`/`Ellipsis` defaults, incremental Flex/Grid with relayout boundaries |
| `astra-render` | Retained display lists, per-node `clip_rect`, visibility culling, blur-halo damage, `BackdropMaterial` & `EffectPolicy` |
| `astra-text` | `fontdb` + `rustybuzz` + `swash` shaping, glyph atlas, word/char wrapping & ellipsis truncation |
| `astra-platform` | Window lifecycle, IME, accessibility, gestures (`Tap`/`Drag`/`Pinch`/`Swipe`), i18n/RTL, `SystemPreferences`, chrome, notifications & OS service ports |
| `astra-widgets` | `View` trait, Material 3 form controls, overlays, navigation/scaffolding, `Table`, `DatePicker`, `ColorPicker`, virtualized lists |
| `astra-embedded` | `no_std` with default features disabled; `DisplayDriver`, rotary encoders, static buffers, and partial strip refresh |

### Workspace Crates (`crates/`)

| Crate | Responsibility |
| --- | --- |
| `astra` | Facade, `astra::prelude::*`, `col!`/`row!` macros, ergonomic builders, core visual metaphor packs & 24 opt-in domain widget suites |
| `astra-app` | Window and input management (`run_app`, `AppConfig`), GPU presentation, loopback automation bridge & windowed examples |
| `astra-3d` | Optional safe-Rust 3D math, procedural meshes, and backend-agnostic DisplayList scene renderer (`viewport-3d`) |
| `astra-animation` | Physics springs (`SpringSpec`, 240 Hz RK4), `CubicBezier` easings, `Animatable<T>`, idle-safe `AnimationClock`, Flash-inspired `MovieClip` |
| `astra-image` | Non-blocking image decoding and byte-budget LRU cache |
| `astra-video` | Backend-agnostic video playback contracts, A/V sync clock, non-blocking frame mailbox & reactive player controller |
| `astra-video-native` | Command queues, frame mailboxes, and native surface adapters (hosts supply the decoder and submit decoded surfaces) |
| `astra-macros` | `#[component]` attribute macro |
| `astra-devtools` | `InspectorSnapshot`, `FrameBudget` (60Hz/120Hz percentiles), `DebugOverlays`, and automation audit engine |
| `astra-render-wgpu` | Hardware-accelerated `wgpu` backend (Metal/Vulkan/DX12/WebGPU) with retained layers, scissor clipping, Dual Kawase blur & Liquid Glass shader |
| `astra-render-metal` | Direct native Metal render backend for Apple platforms (bypasses `wgpu`/`naga` overhead) |
| `astra-render-software` | CPU partial-refresh software backend bridging `astra-render` DisplayLists to `astra-embedded` DisplayDrivers |
| `astra-ide-demo` | Host-agnostic native IDE demo exercising explorer, syntax highlighting, Quick Open, terminal & Liquid Glass |

## Full Verification Suite

```sh
cargo build --workspace --locked
cargo test --workspace --locked
cargo run --locked --example counter
cargo clippy --locked --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --workspace
cargo test --workspace --all-features --locked
```
