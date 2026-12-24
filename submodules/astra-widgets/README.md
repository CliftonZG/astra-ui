# astra-widgets

Declarative `View` trait, SwiftUI/Compose-style widget descriptors, navigation stack, and O(1) virtualized lists/data grids for Astra UI.

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
