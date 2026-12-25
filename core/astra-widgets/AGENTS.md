# AGENTS.md

- **Purpose**: Declarative widget library (`View`, `VStack`, `HStack`, `Text`, `Button`, `NavigationStack`, `VirtualListModel`, `DataGridModel`).
- **Constraints**: Zero host-app names, zero `jni`/`uniffi`, zero cross-repo path deps. Every `.rs` file ≤ 500 lines.
- **Verification**: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
