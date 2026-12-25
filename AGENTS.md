# AGENTS.md

- **Human readability is a release requirement.** Apply [the developer experience standard](CONTRIBUTING.md#developer-experience) to every Astra UI change, including the `core/` crates, examples, and tests. Review the caller’s code first, then the implementation. If a developer needs an AI explanation to use or change it, simplify it before marking it done.
- **Purpose**: Single monorepo workspace coordinating `astra-reactive`, `astra-style-layout`, `astra-render`, `astra-platform`, `astra-widgets`, `astra-macros`, `astra-devtools`, `astra-render-wgpu`, and `astra`.
- **Folder structure**: Group files into cohesive domain folders (`platform/`, `renderer/`, `shaders/`, `runtime/`, `layout/`, `paint/`, `widgets/`, `text/`, etc.) before any `src/` directory exceeds **8 top-level files**. Never mix shaders, OS platform adapters, and core engine logic in a flat directory. Keep crate-root `pub use` re-exports stable when reorganizing.
- **Constraints**: Keep every `.rs` file ≤ 500 lines. Never duplicate subsystem logic inside `astra` — coordinate cleanly through the workspace crates.
- **Verification (all four must pass on Linux before marking any task done)**: `cargo test --workspace && cargo run --example counter && cargo clippy --all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`. The gate is not advisory: if you cannot run it, you cannot claim it passes.

## Discipline — non-negotiable for every change

These rules exist because each was violated in the past and shipped a broken `main`.

- **Run the gate, on Linux, before claiming done.** CI runs on `ubuntu-latest`. Never assume a macOS/iOS-only path compiles elsewhere. Any `#[cfg(test)]` or platform-gated module must build on the host that CI uses — put platform-only imports and tests behind the *same* `#[cfg(...)]` as the code they exercise.
- **Docs are code. Every `rust` code block must compile.** Wire user-facing guides (`README.md`, `docs/*.md`) into a crate as `#[doc = include_str!(...)]` doctests (`astra-app` can see the full public surface) and keep them green. Mark feature-gated snippets `rust,ignore` with a one-line reason. Never write an example you have not compiled.
- **Teach the blessed API only.** Examples and docs use the day-to-day API (`signal`/`memo`/`effect`, `col!`/`row!`/`txt!`, `button().on_click(..)`, the `*_bind` helpers, `.bold()`). The low-level `ReactiveRuntime` + `Signal::new(&rt, ..)` tier is for library authors; mention it only under an explicit "Advanced" note.
- **The README and CHANGELOG must describe what the repo actually is.** The `core/` crates are path-referenced first-party foundation crates tracked directly in this repo — not git submodules. Do not reintroduce a `submodules/` directory, `submodules: recursive`, a `.gitmodules`, or "standalone repositories" wording.
- **`Cargo.lock` is committed.** Keep it in sync and verify with `cargo build --workspace --locked`. Do not re-add it to `.gitignore`.
- **No panics in library hot paths; make the message actionable.** In `astra-reactive`, layout, paint, and text code, an `expect`/`panic!` message must tell the caller what they did wrong and how to fix it (see `astra-reactive/src/cx.rs`). Prefer returning `Option`/`Result` over panicking on recoverable input. Panics are acceptable only for genuine "cannot continue" invariants (e.g. GPU device init).
- **Keep user-facing traits friendly.** Public traits a newcomer implements or satisfies (e.g. `View`) carry `#[diagnostic::on_unimplemented]` with a concrete hint. Keep it when editing the trait.
- **Scoped diffs only.** Do not sweep pre-existing `rustfmt` drift into an unrelated change; format only the lines you touch and keep each PR to one concern.
