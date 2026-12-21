# Astra UI Architecture

**One declarative UI framework. Multiple rendering environments.**

Astra UI separates application authoring from reactive state, incremental style/layout, retained scene graphs, and hardware-specific rendering backends across 8 focused private repositories:

```text
Application API (astra + astra-macros)
        │
        ▼
Reactive Runtime (astra-reactive)
   Signals · Memo::new_eq (backdating cutoff) · untracked · Effects · Scopes · Batching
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
| Targets | Desktop, Mobile, Web | Microcontrollers, Embedded Linux, Industrial Panels |
| Rendering | `wgpu` SDF + Swash R8 atlas + offscreen backdrop | CPU horizontal-strip partial refresh |
| Memory | Pooled/cached GPU resources | `#![no_std]`, `MemoryBudget`, `StaticDrawBuffer<N>` |
| Updates | Scissored `OverlayPartial` fast path | Exact dirty-region SPI/framebuffer transfers |
| Input | Mouse, Keyboard, Touch, IME | Touch, Rotary Encoder, Hardware Buttons |

## Existing Ecosystem Reuse
- `design-engines` — WCAG contrast auditing, spacing scale, spring physics
- `keymap-and-commands-engine` — multi-chord leader keymaps, `M-x` fuzzy commands, macros
- `ui-surface-inspector-engine` — declarative JSON/TOML per-surface overrides & click-to-inspect metadata
- `workspace-layout-engine` — binary split trees, magnetic docking, perspectives
