# Contributing

- Keep this crate zero-dependency and `#![no_std]`-clean (`cargo check --no-default-features`).
- Keep all Rust source files ≤ 500 lines.
- Before opening a PR, run:
  `cargo test --workspace && cargo check --no-default-features && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
