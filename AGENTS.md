# AGENTS.md

- **Purpose**: Umbrella workspace coordinating `astra-reactive`, `astra-style-layout`, `astra-render`, `astra-platform`, `astra-widgets`, `astra-macros`, `astra-devtools`, and `astra`.
- **Constraints**: Keep every `.rs` file ≤ 500 lines. Never duplicate subsystem logic inside `astra` — coordinate cleanly through the submodules.
- **Verification**: `cargo test --workspace && cargo run --example counter && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
