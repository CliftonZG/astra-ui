# Astra UI Cookbook

Short copy-paste recipes for the most common tasks.

## 1. Stop Downstream State Propagation (`Memo::new_eq`)

```rust
use astra::prelude::*;

let runtime = ReactiveRuntime::new();
let scope = runtime.create_scope(None);
let raw = Signal::new(&runtime, 10);
let clamped = Memo::new_eq(&runtime, scope, {
    let raw = raw.clone();
    move || raw.get().clamp(0, 100)
});

raw.set(120); // clamped -> 100 (subscribers notified)
raw.set(150); // clamped still 100 (subscribers skipped!)
```

## 2. Wrap Paragraphs & Truncate Single Lines

```rust
use astra_text::{FontStyle, ParagraphOptions, TextEngine, TextOverflow, TextWrap};

let mut engine = TextEngine::new();
let wrapped = engine.layout_paragraph(
    "Long chat message that resizes its card smoothly.",
    FontStyle::Sans,
    12.0,
    ParagraphOptions {
        max_width: 180.0,
        wrap: TextWrap::Word,
        overflow: TextOverflow::Ellipsis,
        ..ParagraphOptions::default()
    },
);

let single_line = engine.layout_paragraph(
    "very/deep/nested/filename.rs",
    FontStyle::Sans,
    12.0,
    ParagraphOptions {
        max_width: 140.0,
        wrap: TextWrap::None,
        overflow: TextOverflow::Ellipsis,
        max_lines: Some(1),
        ..ParagraphOptions::default()
    },
);
```

## 3. Clip Overlays & Skip Offscreen Updates

```rust
use astra::render::{LayerId, Rect, RenderTree};

let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
let editor_clip = Rect::new(240.0, 72.0, 700.0, 500.0);
let mut tree = RenderTree::new();

tree.insert_on_layer(100, LayerId::OVERLAY, Rect::new(300.0, 120.0, 2.0, 18.0), None);
tree.set_clip_rect(100, Some(editor_clip));

if !tree.is_node_visible(100, viewport) {
    // Disarm blink/animation timer — 0 CPU wakeups, 0 GPU frames.
}
```

## 4. Spring Motion & Curves

```rust
use astra::prelude::*;

let mut opacity = Animatable::new(0.0_f32);
opacity.animate_tween(1.0, TweenSpec::new(0.25, CubicBezier::FAST_OUT_SLOW_IN));

let mut offset = Animatable::new(40.0_f32);
offset.animate_spring(0.0, SpringSpec::SNAPPY);
```

## 5. Tiered Liquid Glass with Per-Surface Override

```rust
use astra::render::{BackdropMaterial, ColorRgba, EffectPolicy, EffectQuality};

let glass = BackdropMaterial::LiquidGlass {
    tint: ColorRgba { r: 0.99, g: 0.995, b: 1.0, a: 0.62 },
    blur_radius: 18.0,
    refraction: 14.0,
    dispersion: 1.6,
    rim_light: 0.72,
    thickness: 22.0,
    saturation: 1.28,
};

// Respect global user/OS setting:
let normal = glass.resolve_for(EffectQuality::Balanced, EffectPolicy::FollowGlobal);
// Force one hero surface to stay Ultra even in battery saver:
let hero = glass.resolve_for(EffectQuality::Opaque, EffectPolicy::Force(EffectQuality::Ultra));
```

## 6. Embedded `#![no_std]` Partial Refresh

```sh
cargo run -p astra-render-software --example embedded_clock
```

The software/embedded backend automatically resolves every `BackdropSurface` to `EffectQuality::Opaque` (zero blur passes) and only transfers changed horizontal strips over SPI/RGB buses.
