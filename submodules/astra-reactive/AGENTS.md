# AGENTS.md

- **Purpose**: Pure-Rust fine-grained reactive graph (`Signal`, `State`, `Store`, `Memo`, `Effect`, `Scope`, `batch`, `transaction`).
- **Constraints**: Single-threaded UI reactivity by default (zero `Send`/`Sync` tax on signals). Zero host-app names, zero `jni`/`uniffi`, zero cross-repo path deps. Every `.rs` file ≤ 500 lines.
- **Verification**: `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
