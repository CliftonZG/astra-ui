# astra-render

Retained-mode display lists, incremental paint invalidation with damage rects, explicit GPU resource pooling, and the pluggable `RenderBackend` trait (with `HeadlessBackend` for deterministic tests & profiling).

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
