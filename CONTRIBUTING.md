# Contributing

- Keep all Rust source files ≤ 500 lines.
- Standalone subsystems live in their own repositories under `submodules/`.
- Before opening a PR, run:
  `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
