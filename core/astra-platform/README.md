# astra-platform

Multiplatform window lifecycle, input/IME, clipboard/dialog ports, view-tree-level accessibility semantics, keyboard focus traversal, and platform adapter traits (desktop-first, mobile & Web/WASM-ready).

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
