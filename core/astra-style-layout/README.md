# astra-style-layout

Focused hybrid styling (SwiftUI-style modifiers + `.class` / `:hover` CSS stylesheet cascade) and incremental Flexbox/Grid/Constraint layout engine for Astra UI.

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
