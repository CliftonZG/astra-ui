# astra-embedded

LVGL-inspired **`#![no_std]`** embedded profile for Astra UI — zero external dependencies, strict static memory budgets, hardware display & input driver abstractions, and zero-allocation horizontal-strip partial rendering for SPI, RGB, MIPI DSI, Memory LCD, and e-paper displays.

## Run checks

```sh
cargo test --workspace
cargo check --no-default-features
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
