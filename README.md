<div align="center">

# Astra UI

**A declarative, retained-mode Rust UI framework with fine-grained reactivity, GPU Liquid Glass, and batteries-included interactive instrument & domain widget suites.**

[![Safe Rust](https://img.shields.io/badge/unsafe-forbidden%20in%20core-2ea44f.svg)](crates/astra/src/lib.rs)
[![Renderers](https://img.shields.io/badge/renderers-wgpu%20%7C%20Metal%20%7C%20CPU-3b82f6.svg)](docs/PLATFORMS_AND_ECOSYSTEM.md)
[![Targets](https://img.shields.io/badge/targets-Desktop%20%7C%20Mobile%20%7C%20WebGPU%20%7C%20no__std-8b5cf6.svg)](docs/PLATFORMS_AND_ECOSYSTEM.md)

[Quick Start](#quick-start) · [Live Previews](#visual-showcase) · [Core Concepts](#three-concepts-to-build-an-app) · [Widget Suites](docs/WIDGET_SUITES.md) · [Documentation](#documentation)

<br/>

<img src="docs/assets/astra_showcase.gif" alt="Astra UI live widget showcase" width="840" />

</div>

---

## Visual Showcase

Every preview below is rendered live by Astra's pure-Rust rendering pipeline with zero external image assets.

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/studio_hardware.png" alt="Studio Hardware & Audio Metaphors" width="100%" /><br/>
      <strong>Studio Hardware & Audio</strong><br/>
      <sub>Faders, stereo LED & analog VU meters, 7-segment, flip-clock, MPC pads & DIP bank</sub><br/>
      <code>cargo run -p astra-app --example demo_studio_hardware</code>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/cockpit_telemetry.png" alt="Aviation, Automotive & Telemetry Cockpit" width="100%" /><br/>
      <strong>Cockpit & Telemetry</strong><br/>
      <sub>Artificial horizon, compass heading tape, arc tachometer & phosphor radar scope</sub><br/>
      <code>cargo run -p astra-app --example demo_cockpit_telemetry</code>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/creative_optical.png" alt="Creative, Optical & Modular Synthesis" width="100%" /><br/>
      <strong>Creative, Optical & Modular</strong><br/>
      <sub>Eurorack patchbay, cubic-bezier easing editor, HSV hue wheel & camera iris</sub><br/>
      <code>cargo run -p astra-app --example demo_creative_optical</code>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/desk_instruments.png" alt="Analog Time & Desk Instruments" width="100%" /><br/>
      <strong>Time & Desk Instruments</strong><br/>
      <sub>Chronograph watch, 24h radial sleep ring, Nixie tubes, LED marquee & thermometer</sub><br/>
      <code>cargo run -p astra-app --example demo_desk_instruments</code>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/assets/retro_hud.png" alt="Retro Media, Scope & Gaming HUD" width="100%" /><br/>
      <strong>Retro Media, Scope & HUD</strong><br/>
      <sub>Cassette deck reels, XY Lissajous CRT oscilloscope, 8-way fightstick & HUD bar</sub><br/>
      <code>cargo run -p astra-app --example demo_retro_hud</code>
    </td>
    <td align="center" width="50%">
      <img src="docs/assets/paper_editorial.png" alt="Physical Paper, Editorial & Tickets" width="100%" /><br/>
      <strong>Paper, Editorial & Tickets</strong><br/>
      <sub>Cover-Flow strip, draggable corkboard notes, perforated boarding pass & book spread</sub><br/>
      <code>cargo run -p astra-app --example demo_paper_editorial</code>
    </td>
  </tr>
</table>

> **41 live domain & visual metaphor screenshots** (Trading, Video NLE, CAD/PCB, Terminal, Spreadsheet, SQL Studio, Observability, AI Chat, OxiTeX, 3D Viewport, Whiteboard, and more) are cataloged in [**docs/WIDGET_SUITES.md**](docs/WIDGET_SUITES.md).

---

## Why Astra UI?

- **Fine-Grained Reactivity** — Copyable UI-thread `signal`, `memo`, and `effect` handles with `batch_updates` and scoped disposal — no `Arc<Mutex<_>>` ceremony.
- **Retained Incremental Engine** — Diffed widget trees, relayout boundaries, visibility culling, and blur-halo damage tracking keep idle frames at 0% CPU and interactive drags silky smooth.
- **Modern Visual Ceiling** — Native Dual-Kawase **Liquid Glass** (`frosted_glass`), Oklab conic gradients, squircles, RK4 physics springs, and vector canvas drawing in pure safe Rust.
- **Multi-Backend & Multi-Target** — Hardware-accelerated `wgpu` (Metal / Vulkan / DX12 / WebGPU), direct native Metal on Apple platforms, and a `no_std` CPU partial-refresh backend for embedded displays.
- **Lean by Default, Batteries on Demand** — Core widgets + 10 visual metaphor packs compile fast out of the box, with [24 opt-in Cargo feature suites](docs/WIDGET_SUITES.md) (IDE, Spreadsheet, Video NLE, Trading, CAD/PCB, Terminal, AI Chat, and more).
- **Live Inspection & UI Auditing** — Built-in opt-in loopback devtools bridge (`ASTRA_DEVTOOLS_PORT`) for semantic snapshots, layout overflow audits, click/drag automation, and screenshot capture.

---

## Quick Start

Run any windowed example directly from a fresh clone (all `core/` crates live directly in this monorepo — no git submodules):

```sh
cargo run -p astra-app --example quick_app             # Live reactive counter window
cargo run -p astra-app --example interactive_showcase  # Buttons, switches, sliders, progress
cargo run -p astra-app --example rich_surfaces         # Oklab gradients, squircles, Liquid Glass
cargo run -p astra-app --example demo_oxitex           # Live LaTeX input and typeset equations
cargo run -p astra-app --example demo_tactile_controls # Jog wheel, tumbler lock & safety interlocks
```

A complete GPU-accelerated app is a single `build` closure passed to `run_app`:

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

### Three Concepts to Build an App

1. **State (`signal`, `memo`, `effect`)** — Copyable UI-thread handles. Wrap related writes in `batch_updates` so observers fire once.
2. **View (`col!`, `row!`, `txt!`, `button`, …)** — Plain Rust functions returning declarative trees. Color modifiers accept `Color`, `astra::render::ColorRgba`, and `[f32; 4]`.
3. **Retained Frames** — `run_app` reconciles updates against the mounted tree and reuses unchanged layout/paint work. Use `.key(...)` for reorderable lists, `request_animation_frame()` while animating, and `astra_app::wake()` from background threads.

---

## Documentation

| Guide | What's Inside |
| --- | --- |
| [**Getting Started**](docs/GETTING_STARTED.md) | 5-minute walkthrough from Hello World to springs and Liquid Glass |
| [**Cookbook**](docs/COOKBOOK.md) | Copy-paste recipes for state, wrapping, clipping, animation, glass, embedded, and [math](docs/COOKBOOK.md#16-typeset-a-latex-formula) |
| [**Widget Suites & Demos**](docs/WIDGET_SUITES.md) | All 10 core visual metaphor packs + 24 opt-in domain Cargo feature suites |
| [**Platforms & Ecosystem**](docs/PLATFORMS_AND_ECOSYSTEM.md) | Desktop, Android, iOS, WebGPU/WASM, `no_std` embedded setup & full crate map |
| [**Architecture**](docs/ARCHITECTURE.md) | Subsystem boundaries and the incremental layout/render pipeline |
| [**Packaging**](docs/PACKAGING.md) | Bundling, entitlements, icons, and cross-platform release distribution |
| [**Token Efficiency**](docs/TOKEN_EFFICIENCY.md) | Blueprint UI compiler and token-efficient declarative patterns |
| [**Framework Lessons**](docs/FRAMEWORK_LESSONS.md) | Architectural lessons and design trade-offs |

---

## Contributing & Verification

See [CONTRIBUTING.md](CONTRIBUTING.md) for developer-experience standards and PR guidelines. Before opening a PR, verify the workspace locally:

```sh
cargo test --workspace --locked && cargo clippy --locked --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --workspace
```
