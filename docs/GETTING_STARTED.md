# Getting Started with Astra UI

A 5-minute path from an empty file to a running window. Everything here uses the
day-to-day API from `astra::prelude::*` and `astra-app` — the same code the
`astra-app` examples run.

## 1. A View Is a Function

Import the prelude and write ordinary Rust functions using `col!`, `row!`, `txt!`,
and the lowercase builders (`button`, `text`, `slider`, …):

```rust
use astra::prelude::*;

fn hello(name: &str) -> impl View {
    col![12.0;
        txt!("Hello, {name}!").font_size(24.0).bold(),
        row![8.0;
            button("Cancel"),
            button("Continue").style(ButtonStyle::Primary),
        ],
    ]
    .pad(24.0)
}
# let _ = hello("Astra");
```

`col!` / `row!` expand to `VStack::new(..)` / `HStack::new(..)`, so you get full
`rust-analyzer` completion and ordinary compiler errors. Weights are typed
methods, not strings: use `.bold()`, `.medium()`, or `.font_weight(FontWeightMode::Bold)`.

## 2. Reactive State Without Boilerplate

`signal(v)` creates a `Copy` handle — no `&runtime`, no `.clone()` to move it into
a closure. `memo(..)` derives a value and only notifies downstream when the result
actually changes:

```rust
use astra::prelude::*;

let count = signal(0_i32);
let is_even = memo(move || count.get() % 2 == 0);

count.set(2);
assert!(is_even.get());   // 2 is even

count.update(|n| *n += 1);
assert!(!is_even.get());  // now 3
```

Because the handle is `Copy`, the same `count` moves into as many event closures as
you need:

```rust
use astra::prelude::*;

let count = signal(0_i32);
let controls = row![10.0;
    button(" - ").on_click(move || count.update(|n| *n -= 1)),
    button(" + ").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
];
# let _ = controls;
```

Peek without subscribing with `untrack(|| count.get())`, and run side effects with
`effect(move || { /* re-runs when read signals change */ })`.

## 3. Two-Way Bindings for Form Controls

`switch_bind`, `checkbox_bind`, `slider_bind`, and `text_field_bind` wire a control
directly to a signal, replacing the read-plus-write pair:

```rust
use astra::prelude::*;

let notifications = signal(true);
let volume = signal(0.5_f32);
let query = signal(String::new());

let settings = col![12.0;
    text_field_bind("Search...", query),
    switch_bind("Notifications", notifications),
    slider_bind(volume, 0.0, 1.0),
];
# let _ = settings;
```

## 4. Safe Layout & Overflow Defaults

Unlike CSS (which spills content out of boxes), Astra UI defaults to:

- **`Overflow::Clip`** on container content boxes (shadows and borders stay unclipped).
- **`TextWrap::Word`** inside bounded widths (falling back to character breaks for long URLs/tokens).
- **`TextOverflow::Ellipsis`** (`…`) when `max_lines` or a fixed height is reached.

Opt out explicitly for badges, popovers, or code lines:

```rust
use astra::prelude::*;
use astra::style_layout::{Overflow, TextOverflow, TextWrap};

let badge = Style::new()
    .overflow(Overflow::Visible)
    .text_wrap(TextWrap::None)
    .text_overflow(TextOverflow::Clip);
# let _ = badge;
```

## 5. Physics Animations (Zero Idle CPU)

```rust
use astra::prelude::*;
use astra::animation::{Animatable, SpringSpec};

let mut panel_x = Animatable::new(0.0_f32);
panel_x.animate_to(240.0, SpringSpec::SMOOTH);

while panel_x.is_running() {
    panel_x.tick(1.0 / 60.0);
}
// Once settled, stop scheduling frames — zero idle CPU wakeups.
assert!((panel_x.get() - 240.0).abs() < 1.0);
```

## 6. Run It in a Window

Pass a `build` closure to `run_app`. It returns a fresh `View` each frame and reads
your signals, so the window stays in sync with state:

```rust,no_run
use astra::prelude::*;
use astra_app::{run_app, AppConfig};

fn main() {
    let count = signal(0_i32);

    let cfg = AppConfig::default()
        .title("Astra UI — Counter")
        .size(360.0, 200.0);

    run_app(cfg, move || {
        col![16.0;
            txt!("Count: {}", count.get()).font_size(22.0).bold(),
            row![10.0;
                button(" - ").on_click(move || count.update(|n| *n -= 1)),
                button(" + ").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
            ],
        ]
        .pad(24.0)
    });
}
```

For a quick prototype with default window settings, `astra_app::run("Title", build)`
wraps `run_app(AppConfig::default().title("Title"), build)`:

```rust,no_run
use astra::prelude::*;

fn main() {
    astra_app::run("Hello Astra", || txt!("Hello, Astra!").pad(24.0));
}
```

For dynamic bitmaps (charts, QR codes, or `image::DynamicImage::into_rgba8()`), pass
pixels directly to `rgba_image(width, height, rgba)` — the active backend uploads
and coalesces updates automatically (use `rgba_image_id` inside dynamic loops).

Run any of the live examples to see the real pipeline:

```sh
cargo run -p astra-app --example quick_app
cargo run -p astra-app --example interactive_showcase
cargo run -p astra-app --example hello_astra
cargo run -p astra-app --example survey_bench --features accesskit
```

## 7. Next Steps

- [COOKBOOK.md](COOKBOOK.md) — copy-paste recipes for wrapping, clipping, glass, lists, i18n, and testing.
- [ARCHITECTURE.md](ARCHITECTURE.md) — the 7-stage incremental pipeline and subsystem boundaries.

> **Advanced:** `signal`/`memo`/`effect` cover almost every app. The lower-level
> `ReactiveRuntime` + `Signal::new(&runtime, ..)` / `Memo::new_eq(&runtime, scope, ..)`
> API exists for custom runtimes and library authors; reach for it only when you are
> managing scopes yourself.
