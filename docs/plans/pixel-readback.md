# P4: GPU readback / pixel-parity export API — implementation plan

Status: planning only (no code in this change). Branch `main` (P0–P3 merged, green).

## 1. Goal and scope

Expose a reusable, CI-safe pixel-parity / golden-image API: render a `DisplayList`
to an RGBA buffer, hash it, diff it against a golden with tolerance, produce a
structured diff, and export it (PPM, optionally PNG). The **software renderer is the
primary, GPU-free path** and is what the gate exercises. A thin `wgpu`-backed
`readback(...)` reuses the *same* comparison/export types and auto-skips when no GPU
adapter exists, exactly like the existing glass readback test.

Non-goals (explicit): this does **not** establish desktop-GPU text or glass parity.
The software renderer uses schematic 5×7 text and resolves backdrops to opaque solids
(see `crates/astra-render-software/src/lib.rs`), so every software golden is the
software renderer's *own* output, never a desktop-GPU reference. Native IME, window
chrome, and screen-reader checks stay separate (per `docs/FRAMEWORK_LESSONS.md`).

## 2. What already exists (verified in-tree)

- `crates/astra-render-software/src/raster.rs` (385 lines): `RgbaCanvas` with
  `new(w,h,bg)`, `pixel(x,y)->[u8;4]`, `pixel_hash()->u64` (FNV-1a over the byte
  buffer), `diff_count(other, tolerance: u8)->usize`, `to_ppm()->Vec<u8>` (binary P6,
  alpha dropped), and `render(&DisplayList, scale)` / `render_inner(..)`. Public fields
  `width`, `height`, `pixels`. The existing shadow test already asserts that two
  identical renders share a `pixel_hash` and `diff_count(.., 0) == 0`, i.e. the capture
  is already byte-deterministic.
- `crates/astra-render-software/src/lib.rs` (222 lines) re-exports `RgbaCanvas` and owns
  the `text` cargo feature (`dep:astra-text`, optional CPU glyph blitting).
- `crates/astra/src/recording.rs`: `.ice`-style record/replay. `Expect::Pixels(u64)` and
  `Recording::play_with(build, pixels: impl FnMut(&DisplayList) -> Option<u64>)` already
  wire a renderer-produced pixel hash into golden assertions (the doc there points at
  `RgbaCanvas::pixel_hash`). `snapshot_hash(&DisplayList)` hashes the list's debug form.
  P4 builds **on** this: the golden hash is `RgbaCanvas::pixel_hash`, fed through the
  existing `play_with` hook; no parallel golden mechanism is introduced.
- `crates/astra/src/testing/mod.rs`: `TestScene` + `SceneSnapshot { display_list,
  constraints, .. }`. `SceneSnapshot.display_list` is the `DisplayList` P4 captures.
- `crates/astra-render-wgpu/src/renderer/glass/tests.rs`: the `request_adapter -> None`
  skip pattern plus `copy_texture_to_buffer` + `map_async` + `device.poll(Wait)` readback.
  (Note: `FRAMEWORK_LESSONS.md` links this as `src/glass/tests.rs`; the real path is
  `src/renderer/glass/tests.rs` — fix the stale link while editing that doc.)

### Dependency graph (decisive for crate ownership)

- `astra` depends on `astra-render` (and the other submodule crates) but **not** on
  `astra-render-software`.
- `astra-render-software` **dev-depends** on `astra` (`[dev-dependencies] astra = { path
  = "../astra" }`), and depends on `astra-render` + `astra-embedded`.
- `astra-render-wgpu` depends on `astra-render` + `astra-image`; dev-depends on `astra`.
- `astra-app` depends on `astra`, `astra-render-wgpu`, `astra-render`; it is the crate
  that compiles `docs/*.md` as doctests (`#[doc = include_str!("../../../docs/COOKBOOK.md")]`
  in `crates/astra-app/src/lib.rs`). It does **not** currently depend on
  `astra-render-software` and has no `[dev-dependencies]` block.
- `image` 0.25.10 and `png` 0.18.1 are already in `Cargo.lock` (pulled by `astra-image`),
  so adding a PNG encoder introduces no *new* third-party crate, only a new edge.

**Consequence:** the snapshot→canvas convenience **cannot** live in `astra::testing`
(that would make `astra` depend on `astra-render-software` and the dev-dep back onto
`astra` becomes a cycle). The core compare/export **and** the `DisplayList`→canvas helper
both live in `astra-render-software`, which already sees `DisplayList`. `astra-render-wgpu`
gains the optional GPU wrapper (it can depend on `astra-render-software`). Tests that go
`SceneSnapshot` → canvas sit in `astra-render-software`'s own tests (it already dev-deps
`astra`) or in `astra-app`.

## 3. Design decisions

### 3.1 Image / compare type — extend `RgbaCanvas`, add a structured diff

Do **not** introduce a parallel image type. `RgbaCanvas` already is the RGBA8 buffer with
hash/diff/PPM. Add, in a new module `crates/astra-render-software/src/golden.rs` (keeps
`raster.rs` under 500 lines):

- `pub fn capture(list: &DisplayList, width: u32, height: u32, scale: f32, background:
  [u8;4]) -> RgbaCanvas` — the one-call "DisplayList → RGBA" entry point. Internally
  `RgbaCanvas::new(..)` + `render(list, scale)`.
- `pub struct PixelDiff { pub mismatched: usize, pub total: usize, pub max_channel_delta:
  u8, pub first_mismatch: Option<(u32, u32)>, pub tolerance: u8 }` with
  `is_match(&self) -> bool` (`mismatched == 0`) and a `Display`/`summary()` that names the
  first mismatching pixel coordinate, its two RGBA values, and the max channel delta, so a
  failing assertion is actionable (not just a count).
- `impl RgbaCanvas { pub fn diff(&self, golden: &RgbaCanvas, tolerance: u8) -> PixelDiff }`
  — one pass computing `mismatched` (reuse the `diff_count` predicate: any channel delta
  `> tolerance`), `max_channel_delta`, and `first_mismatch` (row-major first pixel with any
  over-tolerance channel). On a size mismatch, return `PixelDiff { mismatched: usize::MAX,
  .. }` consistent with the existing `diff_count` sentinel, and say so in `summary()`.
- Keep `pixel_hash`, `diff_count`, `to_ppm` as-is (back-compat; `recording.rs` and
  existing tests use them).

Keep `PixelDiff` and `capture` re-exported from `lib.rs` next to `RgbaCanvas`.

### 3.2 PNG export — add it, behind a default-off `png` feature

Recommendation: **add PNG**, but gated by a new cargo feature `png` on
`astra-render-software` (default off), so the zero-dep PPM path stays the baseline and the
core crate stays lean for embedded users.

- `[features] png = ["dep:image"]`; `[dependencies] image = { version = "0.25",
  default-features = false, features = ["png"], optional = true }`. `image` 0.25.10 is
  already locked, so `--locked` is unaffected.
- `#[cfg(feature = "png")] impl RgbaCanvas { pub fn to_png(&self) -> Result<Vec<u8>,
  String> }` — encode straight-alpha RGBA8 as a PNG byte vector (map encoder errors to a
  `String`; no panic in a library path). PPM stays always-available and dependency-free.
- The gate runs `cargo test --workspace`, which builds crates with default features only.
  So PNG tests must be `#[cfg(feature = "png")]` *and* the plan adds one gate step that
  runs `cargo test -p astra-render-software --features png` to actually exercise them
  (documented in FEAT-D). Rationale for not defaulting-on: embedded/`no_std`-adjacent
  consumers of this crate should not pull `image` transitively.

### 3.3 Golden-image workflow — reuse the `.ice` hash precedent, add a record mode

- A software golden is declared as a **committed `u64` pixel hash** for hash-only
  assertions (matches `Expect::Pixels` / `recording.rs`), or an on-disk **PPM/PNG file**
  under a test's own fixtures dir when byte-level diffing / visual inspection is wanted.
- Comparison helper (in `golden.rs`): `pub fn assert_golden(canvas: &RgbaCanvas, golden:
  &RgbaCanvas, tolerance: u8) -> Result<(), PixelDiff>` returning the structured diff on
  failure. Tests turn `Err(diff)` into a panic carrying `diff.summary()`.
- **Record/update mode, never auto-overwrite.** Gate on an env var
  `ASTRA_UPDATE_GOLDENS=1` (consistent with the opt-in spirit of the `.ice` record flow):
  a helper `pub fn maybe_update_golden(path: &Path, canvas: &RgbaCanvas) -> io::Result<bool>`
  writes the file (PPM, or PNG when the `png` feature is on) and returns `true` *only* when
  the env var is set; otherwise it is a no-op returning `false`. Normal `cargo test` runs
  (env unset) compare and never write. Document that regenerating goldens is a deliberate
  `ASTRA_UPDATE_GOLDENS=1 cargo test -p <crate>` step, mirroring how `.ice` expectations
  are refreshed by hand.
- Determinism caveat baked into the doc: goldens are the software renderer's output;
  5×7 schematic text means they are **not** interchangeable with GPU captures.

### 3.4 Crate ownership and `TestScene` convenience

- Core compare/export + `capture(&DisplayList, ..)` + golden helpers: **`astra-render-software`**
  (sees `DisplayList`, no cycle).
- Snapshot→canvas convenience: a free fn in `astra-render-software`,
  `pub fn capture_snapshot_like(list: &DisplayList, size: (u32,u32), scale: f32, bg:
  [u8;4]) -> RgbaCanvas` is just `capture(..)`; tests call it as
  `capture(&scene.render(view).display_list, w, h, scale, bg)`. We do **not** add a method
  to `TestScene`/`SceneSnapshot` in `astra`, because that would force `astra` to depend on
  `astra-render-software` and create a dependency cycle (the crate already dev-deps
  `astra`). This is called out as an explicit layering decision, not an oversight.
- Optional GPU wrapper: **`astra-render-wgpu`**, which adds a dependency on
  `astra-render-software` so its readback returns the same `RgbaCanvas` / `PixelDiff`.

### 3.5 Optional GPU readback — same types, auto-skip without an adapter

In `astra-render-wgpu`, add `src/readback.rs`:
`pub fn readback_rgba(gpu: &GpuContext, width: u32, height: u32, draw: impl FnOnce(&mut
wgpu::CommandEncoder, &wgpu::TextureView)) -> RgbaCanvas` that creates an
`Rgba8UnormSrgb` `COPY_SRC | RENDER_ATTACHMENT` target, runs `draw`, then
`copy_texture_to_buffer` + `map_async(Read)` + `device.poll(Wait)` (the exact pattern in
`renderer/glass/tests.rs`), handling the 256-byte `bytes_per_row` alignment and
un-padding rows back into a tight `RgbaCanvas.pixels`. Adapter acquisition stays the
caller's job so the test can `request_adapter -> None` → `eprintln!("… no GPU adapter")`
→ `return`. The GPU test is `#[ignore]`-free but self-skipping (same as the existing one),
so the default gate never needs a GPU. Result type is `RgbaCanvas`, so `hash` / `diff` /
`to_ppm` / `to_png` all work identically on GPU output.

### 3.6 Determinism

Software capture is already byte-stable (the shadow test proves `pixel_hash` equality
across two renders). The rasterizer uses fixed subsampling, no wall-clock, no threads. The
golden assertion is: for hash-only goldens, `canvas.pixel_hash() == GOLDEN_HASH`; for file
goldens, `canvas.diff(&golden, tolerance).is_match()`. Tests that involve text must either
avoid text or pin it, and are documented as software-profile-only.

## 4. File-by-file change map (all ≤ 500 lines)

New / edited files:

1. `crates/astra-render-software/src/golden.rs` **(new, ~180–230 lines)** — `PixelDiff`,
   `RgbaCanvas::diff`, `capture`, `assert_golden`, `maybe_update_golden`, `to_png`
   (feature-gated), and a `#[cfg(test)] mod tests`.
2. `crates/astra-render-software/src/lib.rs` **(edit, +~6 lines)** — `pub mod golden;`
   and `pub use golden::{PixelDiff, capture, assert_golden};` (and `to_png` is a method,
   re-exported via `RgbaCanvas`).
3. `crates/astra-render-software/src/raster.rs` **(no behavioral change; optional: move
   `diff`/`PixelDiff` out if `golden.rs` imports internals)** — currently 385 lines; keep
   new code in `golden.rs` to stay well under 500. `RgbaCanvas` fields are already `pub`,
   so `golden.rs` can build the diff without touching `raster.rs`.
4. `crates/astra-render-software/Cargo.toml` **(edit)** — add optional `image` dep and
   `png` feature; `image` already in lock.
5. `crates/astra-render-wgpu/src/readback.rs` **(new, ~120–180 lines)** — `readback_rgba`
   returning `RgbaCanvas`, plus a self-skipping `#[cfg(test)] mod tests`.
6. `crates/astra-render-wgpu/src/lib.rs` **(edit, +~2 lines)** — `pub mod readback;`
   re-export.
7. `crates/astra-render-wgpu/Cargo.toml` **(edit)** — add
   `astra-render-software = { path = "../astra-render-software" }`.
8. `crates/astra-app/Cargo.toml` **(edit)** — add a `[dev-dependencies]` block with
   `astra-render-software = { path = "../astra-render-software" }` (+ `png` feature if the
   COOKBOOK doctest exports PNG) so the new COOKBOOK recipe compiles as a doctest.
9. `docs/COOKBOOK.md` **(edit)** — one new doctest-compiled recipe (see §7).
10. `docs/FRAMEWORK_LESSONS.md` **(edit, 1 line)** — fix the stale glass-test link to
    `../crates/astra-render-wgpu/src/renderer/glass/tests.rs`.
11. `CHANGELOG.md` **(edit)** — note the pixel-parity API under the unreleased section.

No file is expected to exceed 500 lines. `golden.rs` is deliberately a separate module so
`raster.rs` does not grow past its current 385.

## 5. Determinism / hashing contract (restated for implementers)

- Hash: `RgbaCanvas::pixel_hash()` (existing FNV-1a over `pixels`). Goldens stored as
  `u64` or as PPM/PNG bytes.
- Identical `(DisplayList, size, scale, background)` ⇒ identical `pixels` ⇒ identical hash
  and `diff_count == 0` (already demonstrated in `raster.rs` tests).
- `tolerance` is a per-channel `u8` threshold (`abs_diff > tolerance` counts as a
  mismatch), matching `diff_count`.

## 6. Red → green task breakdown

Each FEAT ends by running the full Linux gate:
`cargo test --workspace && cargo run -p astra --example counter && cargo clippy
--all-targets -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
with the pinned toolchain env and `--locked`. FEAT-D additionally runs the `png` feature
tests.

- **FEAT-A — environment baseline (chore).** Run the gate as-is on `main` to confirm green
  before changes. No code. Record the baseline in the task findings.
- **FEAT-B — core compare/export in `astra-render-software` (feat).** Add `golden.rs`
  (`PixelDiff`, `RgbaCanvas::diff`, `capture`, `assert_golden`, `maybe_update_golden`),
  wire `lib.rs` re-exports. Tests: known-`DisplayList` stable hash; two identical captures
  diff to zero; one-pixel-changed capture yields `mismatched == expected_count` within and
  outside tolerance; size-mismatch sentinel; `PixelDiff::summary()` names the first
  mismatch; PPM header + dimensions + body length are correct and round-trip the P6 header.
  Gate.
- **FEAT-C — PNG export behind `png` feature (feat).** Add optional `image` dep + feature;
  `#[cfg(feature="png")] to_png`. Tests (feature-gated): PNG magic bytes, decoded
  dimensions equal canvas dimensions, decoded pixels match within tolerance 0 on an opaque
  canvas. Gate, **plus** `cargo test -p astra-render-software --features png`.
- **FEAT-D — optional wgpu readback wrapper (feat).** Add `astra-render-software` dep to
  `astra-render-wgpu`, add `readback.rs` returning `RgbaCanvas`, re-export. Test mirrors
  `glass/tests.rs`: `request_adapter -> None` ⇒ `eprintln!` + `return`; when an adapter
  exists, render a solid-color quad and assert the read-back `RgbaCanvas` matches the
  expected fill within tolerance. Gate (passes with no GPU because the test self-skips).
- **FEAT-E — docs + harness tie-in (docs).** Add the COOKBOOK recipe (software golden from
  a `TestScene` snapshot), add `astra-render-software` to `astra-app` dev-deps so the
  recipe compiles as a doctest, fix the FRAMEWORK_LESSONS link, update CHANGELOG. Gate
  (the `cargo doc` + `cargo test --doc -p astra-app` legs cover the new doctest).

Ordering: B → C → D → E (D depends on B's types; E depends on B/C existing). B, C, D touch
disjoint crates from E's doc edit, but keep them sequential for a clean red→green per FEAT.

## 7. Tests (all CI-safe, no GPU required)

Software path (run by the default gate):
1. Capture a fixed `DisplayList` (e.g. one `RoundedRect`) at a fixed size/scale/bg and
   assert `pixel_hash()` equals a committed constant.
2. Two identical captures ⇒ `diff(.., 0).is_match()` and `mismatched == 0`.
3. Mutate one pixel (or one command) ⇒ `diff(.., tolerance)` reports the expected
   `mismatched` count, correct `first_mismatch`, and `max_channel_delta`; with a tolerance
   above the delta it matches again.
4. PPM export: starts with `P6\n{w} {h}\n255\n`, body length `== w*h*3`.
5. PNG export (feature `png`): valid PNG signature, decoded dimensions equal canvas size.
6. Golden mismatch produces an actionable `PixelDiff` (its `summary()` contains the first
   mismatch coordinate and deltas) — assert on the message.
7. `maybe_update_golden` is a no-op (returns `false`, writes nothing) when
   `ASTRA_UPDATE_GOLDENS` is unset.

GPU path (self-skipping):
8. `readback.rs` test: without an adapter, prints the skip line and returns; with an
   adapter, the read-back `RgbaCanvas` of a solid fill matches within tolerance.

Snapshot tie-in (software, run in `astra-render-software` tests which dev-dep `astra`):
9. `let dl = TestScene::new(..).render(view).display_list; let cv = capture(&dl, w, h, 1.0,
   bg); assert golden hash` — proves the P3 harness → P4 capture path end-to-end without a
   GPU.

## 8. Docs — COOKBOOK recipe (doctest-compiled)

Add to `docs/COOKBOOK.md` a `rust` block (compiled via `astra-app`'s doctest wiring) that:
builds a `TestScene`, renders a small view, captures its `display_list` with
`astra_render_software::capture(..)`, and asserts the software golden with
`assert_golden`/`pixel_hash` plus a one-line note that this is the software profile (5×7
text), not GPU parity. Keep it to the blessed day-to-day API (`col!`/`txt!`/`button()`),
per AGENTS.md. The GPU readback snippet (if shown) is marked `rust,ignore` with the reason
"requires a GPU adapter; see renderer/glass/tests.rs". Requires FEAT-E's `astra-app`
dev-dep edit so the non-ignored block compiles.

## 9. Risks / open questions (with recommended defaults)

- **Where the snapshot→canvas convenience lives.** Default: in `astra-render-software`
  (free `capture` fn), **not** `astra::testing`, to avoid the `astra` ↔
  `astra-render-software` cycle. Recommended and assumed.
- **PNG dependency.** Default: add `image` behind a default-off `png` feature (already in
  lock, zero new third-party crates, keeps embedded-facing core lean). Alternative
  (PPM-only, zero features) is viable if maintainers prefer no feature surface; recommended
  default is to add PNG gated.
- **Gate does not build the `png` feature by default.** Mitigation: FEAT-C/D add an
  explicit `--features png` test run; feature-gated tests otherwise silently wouldn't run
  under `cargo test --workspace`. Recommended and assumed.
- **`astra-render-wgpu` → `astra-render-software` new edge.** Low risk (both already depend
  on `astra-render`); gives the GPU path the shared result type. Recommended.
- **`astra-app` dev-dep addition for the doctest.** Minimal; only a dev-dep, no runtime
  impact. Recommended.
- **Row-stride un-padding in GPU readback.** wgpu requires `bytes_per_row` 256-aligned;
  the wrapper must copy tight rows back out. Called out so the implementer handles it
  (the existing glass test sidesteps it by reading a single 1024-wide row).
- **`raster.rs` size.** At 385 lines it has headroom, but all new code goes in `golden.rs`
  to avoid pushing it toward 500.
- **Irreversibility.** None. All changes are additive (new modules, new optional feature,
  doc edits); no public API is removed or renamed, and `Cargo.lock` is unaffected because
  `image`/`png` are already locked. Maintainer is away; proceed on the recommended defaults
  above.
