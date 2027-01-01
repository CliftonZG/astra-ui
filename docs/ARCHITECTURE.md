# Astra UI Architecture

**One declarative UI framework. Multiple rendering environments.**

The Cargo workspace contains eight first-party foundation crates under `core/` and thirteen application, renderer and tooling crates under `crates/`. Cargo resolves their local path dependencies in one checkout.

```text
Application API (astra + astra-macros)
        │
        ▼
Reactive Runtime (astra-reactive)
   signal · memo · untrack · effect · with_reactive_scope · batch_updates
        │
        ▼
Style & Layout Engine (astra-style-layout)
   Modifiers · Focused CSS Cascade · Incremental Flex/Grid · Relayout Boundaries
        │
        ▼
Retained Render Tree (astra-render)
   LayerId (BACKDROP/OVERLAY) · DamageRegion · FramePlan · ResourcePool
        │
   ┌────┴──────────────────────┬────────────────────────┐
   ▼                           ▼                        ▼
GPU Backend              Software Backend       Embedded Profile
(astra-render-wgpu)      (astra-render-software) (astra-embedded, #![no_std])
wgpu · Metal · WebGPU    CPU · Partial Strips    SPI · RGB · E-Paper · Encoder
   │                           │                        │
   └──────────────┬────────────┴────────────────────────┘
                  ▼
Platform Adapters (astra-platform)
   Window · Unified InputEvent · SemanticsTree · FocusManager
   Windows · macOS · Linux · Android · iOS · Web · Embedded
```

## Two Execution Profiles

| Capability | Full Profile | Embedded Profile (`astra-embedded`) |
| --- | --- | --- |
| Targets | Desktop; Android, iOS and WebGPU with platform integration | Microcontrollers, Embedded Linux, Industrial Panels |
| Rendering | `wgpu` SDF + Swash R8 atlas + offscreen backdrop | CPU horizontal-strip partial refresh |
| Memory | Pooled/cached GPU resources | `#![no_std]`, `MemoryBudget`, `StaticDrawBuffer<N>` |
| Updates | Retained layout and paint, changed vertex uploads, full presentation for exposure or backdrop effects | Dirty-region SPI/framebuffer transfers |
| Input | Mouse, Keyboard, Touch, IME | Touch, Rotary Encoder, Hardware Buttons |

## Window lifecycle

`run_app` and `MultiWindowApp` use the same [event handler](../crates/astra-app/src/runner/events.rs) and [frame submission](../crates/astra-app/src/runner/render.rs). A model change rebuilds the declarative view and reconciles it. Focus and hover changes can refresh the retained tree directly. Unkeyed structural changes can require full replacement. A swapchain image may still need a complete redraw even when only some vertex data changed. The IDE demo manages separate backdrop and overlay layers explicitly.

For custom hosts, `AstraApp::reconcile_and_render` compares a new view with the current tree. `refresh` renders pending changes to the existing tree. `mount_and_render` explicitly replaces the tree, releasing transient focus and drag state. Compatible named text buffers and scroll positions can survive replacement.

The optional AccessKit bridge queues native requests for execution on the UI thread. The desktop devtools command `get_metrics` reports the last submitted frame's elapsed time on that thread, from the start of the build or refresh through the renderer call. It does not measure GPU completion. `capture_screenshot` reads back the wgpu surface on demand. It returns an error when readback is unavailable or a requested output file cannot be created. Use a new `.png` or `.ppm` path.

## Math typesetting

The optional [math widget](../crates/astra/src/ui_widgets/math/mod.rs) delegates syntax to [OxiTeX](https://github.com/CliftonZG/OxiTeX) and typesetting to [OxiTeX Render](https://github.com/CliftonZG/OxiTeX-Render). Cargo fetches both at pinned Git revisions. The renderer maps the syntax tree to Formel's typed layout elements and uses STIX Two Math for font metrics. Astra shares the resulting geometry across measurement, accessibility and painting. It keeps up to 64 small layouts or diagnostics on each UI thread, keyed by source, style and size.

`DrawCommand::GlyphRun` retains the typesetter's font and glyph positions, including variants used to stretch delimiters. `astra-text` rasterizes those IDs at device scale without changing the host's font selection. wgpu, Metal and the software `RgbaCanvas::render_with_text` path use the same atlas interface. The embedded 5×7 strip renderer does not support positioned glyphs. The standalone SVG exporter is disabled in Astra.
