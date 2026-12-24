# Contributing

## Developer experience

Developers should be able to use, debug, and change Astra UI without an AI assistant. Readability is part of correctness.

- **Start with the call site.** Show the common case in a short example or test. Give it sensible defaults. Keep rendering details and bookkeeping inside the framework.
- **Make intent visible.** Prefer `history.previous_command()` to `history.recall(true)`. Use named fields when readers would have to look up what positional values mean.
- **Keep the implementation easy to follow.** Give each function one clear job. Prefer direct control flow and descriptive names. Add an abstraction when it makes the caller or the implementation easier to understand.
- **Write just enough documentation.** Briefly describe public behavior, defaults, and surprising constraints. Use inline comments for non-obvious reasons, invariants, or trade-offs. If a comment has to translate a dense expression, simplify the expression first.

Before merging, read the example as someone new to Astra. Can you tell what it does, where state lives, and how to change it? If the example needs a workaround, flag the framework gap and address it at the source.

## Repository checks

- Keep all Rust source files ≤ 500 lines.
- Standalone subsystems live in their own repositories under `submodules/`.
- Before opening a PR, run:
  `cargo test --workspace && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
