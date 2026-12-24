# AGENTS.md

- **Human readability is a release requirement.** Apply [the developer experience standard](CONTRIBUTING.md#developer-experience) to every Astra UI change, including submodules, examples, and tests. Review the caller’s code first, then the implementation. If a developer needs an AI explanation to use or change it, simplify it before marking it done.
- **Purpose**: Single monorepo workspace coordinating `astra-reactive`, `astra-style-layout`, `astra-render`, `astra-platform`, `astra-widgets`, `astra-macros`, `astra-devtools`, `astra-render-wgpu`, and `astra`.
- **Folder structure**: Group files into cohesive domain folders (`platform/`, `renderer/`, `shaders/`, `runtime/`, `layout/`, `paint/`, `widgets/`, `text/`, etc.) before any `src/` directory exceeds **8 top-level files**. Never mix shaders, OS platform adapters, and core engine logic in a flat directory. Keep crate-root `pub use` re-exports stable when reorganizing.
- **Constraints**: Keep every `.rs` file ≤ 500 lines. Never duplicate subsystem logic inside `astra` — coordinate cleanly through the workspace crates.
- **Verification**: `cargo test --workspace && cargo run --example counter && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`.
