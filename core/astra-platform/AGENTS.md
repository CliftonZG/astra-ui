# AGENTS.md

- **Purpose**: Platform abstraction layer (`PlatformWindow`, `PlatformAdapter`, `SemanticsTree`, `FocusManager`, input/IME/clipboard traits).
- **Constraints**: Zero host-app names, zero `jni`/`uniffi`, zero cross-repo path deps. Every `.rs` file ≤ 500 lines.
- **Verification**: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
