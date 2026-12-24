# AGENTS.md

- **Purpose**: Zero-dependency `#![no_std]` embedded profile (`DisplayDriver`, `PixelFormat`, `EmbeddedInputEvent`, `MemoryBudget`, `StaticDrawBuffer`, `SoftwarePartialRenderer`).
- **Constraints**: Must pass `cargo check --no-default-features`. Zero host-app names, zero `jni`/`uniffi`, zero cross-repo path deps. Every `.rs` file ≤ 500 lines.
- **Verification**: `cargo test --workspace && cargo check --no-default-features && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
