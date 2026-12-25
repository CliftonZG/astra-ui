# astra-text

Text engine for Astra UI combining:
- `fontdb` for cross-platform system font discovery & fallback
- `rustybuzz` for OpenType text shaping
- `swash` for anti-aliased glyph rasterization
- A shelf-packed 1024×1024 `R8` alpha `GlyphAtlas` with incremental dirty-flag tracking for GPU upload

## Run checks

```sh
cargo test --workspace
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace
```
