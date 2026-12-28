# Token-Efficient Authoring in Astra UI

When humans or AI models generate GUIs, most tokens are burned on repeated imports, verbose builder chains, manual spacing/color literals, and boilerplate form wiring. Astra UI cuts token cost across three layers:

## 1. Compact DSL Shorthands (`crates/astra/src/ui_widgets/dsl.rs`)
- `col(gap)` / `row(gap)` instead of `VStack::new(gap)` / `HStack::new(gap)`
- `lbl(s)` / `btn(label, id)` / `inp(placeholder)`
- `kv(key, value)` and `kpi(label, value, delta)` for dashboard readouts

## 2. Schema-Driven Forms (`crates/astra/src/ui_widgets/schema_form.rs`)
Describe an entire validated multi-field form as compact `FieldSpec` rows with built-in required checking instead of writing dozens of chained text fields and error banners.

## 3. Terse Single-Line Spec Parser (`crates/astra/src/ui_widgets/token_budget.rs`)
Turn AI-friendly pipe-delimited specs directly into typed `CompactSpec` items:
- `txt:Welcome back`
- `btn:Save:save_id`
- `kv:Latency|4.2 ms`
- `kpi:Revenue|$42.8K|+12%`

## 4. Semantic Design Tokens (`core/astra-style-layout/src/style_sys/`)
- `design_tokens.rs`: `DesignTokens`, `SemanticPalette::{dark, light, sepia, colorblind_safe}`, `DensityMode`, `CornerMood`
- `theme_overrides.rs`: `ThemePatch` for scoped subtree overrides
- `style_presets.rs`: `callout_style` and `card_style` recipes

## 5. Cross-Disciplinary Utilities (`crates/astra/src/ui_widgets/domain/`)
`math_utils`, `units`, `stats`, `uncertainty`, `geo`, `time_scale`, `chemistry`, `music_theory`, `finance`, `clinical`, `color_math`.
