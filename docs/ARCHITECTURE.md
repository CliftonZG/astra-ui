# Astra UI Architecture

Astra UI separates declarative application authoring from incremental state, style, layout, retained rendering, and native platform integration across 6 focused private repositories:

```text
Application API (astra + astra-macros)
        │
        ▼
Reactive Runtime (astra-reactive)
   Signals · Memos · Effects · Scopes · Batching
        │
        ▼
Style Engine (astra-style-layout)
   Theme Tokens · Focused CSS Cascade · Modifiers
        │
        ▼
Layout Engine (astra-style-layout)
   Incremental Flexbox · Grid · Constraints
        │
        ▼
Retained Render Tree (astra-render)
   Display Lists · Paint Invalidation · ResourcePool · RenderBackend (wgpu-ready)
        │
        ▼
Platform Adapters (astra-platform)
   Window · Input · IME · Accessibility Semantics · FocusManager
        │
        ▼
Windows · macOS · Linux · Android · iOS · Web (WASM/WebGPU)
```

## Existing Ecosystem Reuse Opportunities
- `design-engines` — WCAG contrast auditing, spacing scale, spring physics
- `keymap-and-commands-engine` — multi-chord leader keymaps, `M-x` fuzzy commands, macros
- `ui-surface-inspector-engine` — declarative JSON/TOML per-surface overrides & click-to-inspect metadata
- `workspace-layout-engine` — binary split trees, magnetic docking, perspectives
