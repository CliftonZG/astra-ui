# Contributing

- Keep all Rust source files ≤ 500 lines.
- Keep this crate standalone with zero host-app dependencies and zero `jni`/`uniffi`.
- Before opening a PR, run:
  `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
