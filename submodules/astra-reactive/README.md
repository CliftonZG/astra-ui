# astra-reactive

Fine-grained, single-threaded reactive runtime for Astra UI with scoped ownership, deterministic disposal, lazy glitch-free memos, auto-tracking effects, batched transactions, typed context injection, and async resource state.

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
