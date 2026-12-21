# Getting Started with Astra UI

This 5-minute guide covers every core concept you need to build responsive, low-power UIs with Astra UI.

## 1. Hello View

Import `astra::prelude::*` and write ordinary Rust functions using `col!`, `row!`, and lowercase builders:

```rust
use astra::prelude::*;

#[component]
fn hello_view(name: &str) -> impl View {
    col![12.0;
        text(format!("Hello, {name}!")).font_size(24.0).font_weight("Bold"),
        row![8.0;
            button("Cancel"),
            button("Continue").style(ButtonStyle::Primary),
        ],
    ]
    .padding(24.0)
}
```

These macros expand directly to `VStack::new(...)` / `HStack::new(...)` calls — you get full `rust-analyzer` completion and straightforward compiler errors.

## 2. Reactive State Without Wasted Work

Use `Signal<T>` for mutable state and `Memo::new_eq` to stop downstream updates when a derived value didn't actually change:

```rust
use astra::prelude::*;

let runtime = ReactiveRuntime::new();
let scope = runtime.create_scope(None);
let count = Signal::new(&runtime, 0);
let is_even = Memo::new_eq(&runtime, scope, {
    let count = count.clone();
    move || count.get() % 2 == 0
});

count.set(2); // is_even stays true -> downstream subscribers are NOT re-run
```

Need to peek at a signal without subscribing? Wrap the read in `untracked(|| sig.get())`.

## 3. Safe Layout & Overflow Defaults

Unlike CSS (which defaults to spilling text out of boxes), Astra UI defaults to:

- **`Overflow::Clip`** on container content boxes (decorations like shadows and borders remain unclipped).
- **`TextWrap::Word`** inside bounded widths (falling back to character break for unbroken URLs/tokens).
- **`TextOverflow::Ellipsis`** (`…`) when `max_lines` or fixed height is reached.

Purists and special cases (badges, popovers, code lines) can opt out explicitly:

```rust
use astra::prelude::*;

let badge = Style::new()
    .overflow(Overflow::Visible)
    .text_wrap(TextWrap::None)
    .text_overflow(TextOverflow::Clip);
```

## 4. Physics Animations (Zero Idle CPU)

```rust
use astra::prelude::*;

let mut panel_x = Animatable::new(0.0_f32);
panel_x.animate_to(240.0, SpringSpec::SMOOTH);

while panel_x.is_running() {
    panel_x.tick(1.0 / 60.0);
}
// Once settled, stop scheduling frames — zero idle CPU wakeups.
```

## 5. Transparency & Liquid Glass (With Full Freedom)

Declare material **intent** once with `BackdropMaterial`; users and platforms choose the **budget** (`EffectQuality`: `Opaque`, `Lightweight`, `Balanced` / Frosted, `Ultra` / Liquid Glass). Individual surfaces can override via `EffectPolicy::Force(...)` or `EffectPolicy::Cap(...)`.

## 6. Next Steps

- Run `cargo run -p astra --example settings_panel` to see all of the above in one runnable file.
- Browse [COOKBOOK.md](COOKBOOK.md) for copy-paste recipes.
- Read [ARCHITECTURE.md](ARCHITECTURE.md) to understand the 7-stage incremental pipeline.
