# P2: Deterministic animation & time stepping in the headless `TestScene`

Planning document only. No implementation is included here. The goal is to give
`astra::testing::TestScene` a way to advance animation/time by a chosen, bounded
amount so animated UIs (springs, tweens, caret blink, timers) are testable
deterministically, and so a running animation can never hang a test.

Source goal: `docs/FRAMEWORK_LESSONS.md`, "One harness for developer previews and
regression tests" (lines 178-189): *"Build a small test scene around
`DeclarativeHost` with explicit constraints, environment, controllable time and
input ... Use bounded frame stepping for animations so a blinking caret cannot
hang a test."* Modeled after Flutter's widget tester (advance a frame by a chosen
duration) and Compose's benchmark scene (timestamped rendering).

---

## 1. Grounding: what the code actually does today (verified)

Files read: `crates/astra/src/testing.rs`, `crates/astra/src/runtime/host.rs`,
`crates/astra/src/lib.rs` (`AstraApp`), `crates/astra/src/runtime/timers.rs`,
`crates/astra/src/runtime/executor.rs`, `crates/astra-animation/src/animatable.rs`,
`crates/astra-animation/src/spring.rs`, `crates/astra-animation/src/lib.rs`,
`crates/astra/examples/settings_panel.rs`, `docs/COOKBOOK.md`,
`crates/astra-app/src/lib.rs`, `AGENTS.md`.

### 1a. Animation is entirely caller-driven. `AstraApp` owns no clock.

This is the single most important finding and it decides the scope boundary
(section 4).

- `AstraApp` (`crates/astra/src/lib.rs`, struct at lines ~70-108) has **no**
  `AnimationClock` and **no** `TimerScheduler` field. Its `render_frame`
  (lines ~241-300) increments `frame_index`, runs
  Style -> Layout -> SyncBounds -> Paint -> Composite -> Present, and records a
  `FrameProfile`. It never ticks any clock and has no concept of elapsed time.
- `DeclarativeHost` (`crates/astra/src/runtime/host.rs`) wraps one `AstraApp` via
  `Deref`/`DerefMut`. It exposes `reconcile`, `render`, `refresh`, `mount`,
  `set_theme`. No clock, no timers.
- A workspace-wide search for `AnimationClock` / `TimerScheduler` / `Animatable`
  usage shows the runtime never instantiates them. They appear only in:
  - `crates/astra-animation/` (definitions + crate-level doctest),
  - `crates/astra/examples/settings_panel.rs` (caller builds its own
    `AnimationClock` + `Animatable` and drives them in a bounded
    `while blur.is_running() && frames < 120 { blur.tick(1.0/60.0); }` loop),
  - `docs/GETTING_STARTED.md` and `docs/COOKBOOK.md` recipe #4 (same pattern:
    caller owns the `Animatable` and calls `tick`),
  - `TimerScheduler`'s own unit test in `timers.rs`.

Conclusion: animation and timers in Astra are a **caller-owned** concern. The
app pipeline reacts to state (via reactive bindings / retained edits) and
repaints; it does not own a time source. P2 must therefore make
**caller-held** animations/timers steppable through the scene, not bolt a clock
onto `AstraApp`.

### 1b. The animation primitives are already deterministic by construction.

- `Animatable::<T>::tick(dt: f32) -> bool` returns `true` while running, `false`
  when idle/settled (`crates/astra-animation/src/animatable.rs`, lines ~158-196).
- `AnimationClock::tick(dt: f32) -> bool`, with `spawn_spring`,
  `set_spring_target`, `snap_spring`, `spring_value`, `has_active`,
  `active_count`, `elapsed_secs`, `clear`, `remove` (lines ~260-330).
- Spring integration (`crates/astra-animation/src/spring.rs`) already uses a
  fixed `MAX_SUBSTEP_DT = 1.0/240.0` with a hard `MAX_SUBSTEPS = 10_000` cap, so
  a given `dt` produces the same result regardless of frame cadence and a single
  `tick` cannot loop unbounded. No wall-clock reads anywhere in the primitives.

So determinism is a property of *how the harness feeds `dt`*, not something the
primitives lack. The harness only has to feed a fixed `dt` and never read the
wall clock.

### 1c. `TimerScheduler` is `Instant`-based, not `Duration`-accumulator based.

`TimerScheduler` (`crates/astra/src/runtime/timers.rs`) schedules against
`std::time::Instant`: `start(mode, interval, now, cb)`, `poll_due(now)`,
`next_deadline()`. To drive it deterministically the harness must hold a virtual
"now" `Instant` and advance it by `dt`, then call `poll_due(virtual_now)`. There
is no public API to construct an arbitrary `Instant`, but a fixed base captured
once (`Instant::now()`) plus accumulated `Duration` is reproducible *relative to
that base*, which is all a timer test needs (it asserts on relative firing, not
absolute time). This is the one place a single `Instant::now()` read is
unavoidable; it is captured once at scene creation, never per step, so stepping
stays reproducible.

### 1d. `TestScene` shape and the `settle` precedent.

`crates/astra/src/testing.rs` (~239 lines) holds `host: DeclarativeHost` +
`constraints: Constraints`, and exposes `new`, `render`, `render_with`, `resize`,
`dispatch`, `click_action`, `click_label`, `settle(max_passes) -> usize`, plus an
`AutomationHandler` impl and the `SceneSnapshot` type.

`settle(max_passes)` is the naming/shape precedent to follow: it loops calling
`self.host.refresh(self.constraints)`, counts passes, and **stops early when a
frame does zero work** (`profile.nodes_repainted == 0 && layouts_recomputed == 0`),
bounded by `max_passes`. The new time API mirrors this: bounded loop, early-out
on zero work, return a value that reports what happened.

`FrameProfile` fields used for the zero-work check: `nodes_repainted`,
`layouts_recomputed` (also `nodes_reused`). These are the observable signal for
the idle/zero-work guarantee (section 4d).

### 1e. Docs are doctests; the gate is strict.

- `AGENTS.md`: every `.rs` file <= 500 lines; group files into domain folders
  before a `src/` dir exceeds 8 top-level files; no duplicated subsystem logic in
  `astra`; coordinate through workspace crates; scoped diffs; "no panics in
  library hot paths" (prefer `Option`/bounded returns); teach the blessed API.
- Docs are code: `docs/COOKBOOK.md` (and README, GETTING_STARTED) compile as
  doctests via `crates/astra-app/src/lib.rs`
  (`#[doc = include_str!("../../../docs/COOKBOOK.md")]`, lines ~378-382). A new
  COOKBOOK recipe must compile against the `astra` public surface. Recipe #10 is
  the last recipe today, so the new one is **#11**.
- Gate (Linux), run with the pinned toolchain and writable dirs from the task:
  `cargo test --workspace && cargo run -p astra --example counter &&
  cargo clippy --all-targets -- -D warnings &&
  RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`, all with `--locked`.

---

## 2. The time API on `TestScene` (decision)

The scene cannot tick animations it does not own (section 1a), so the API takes a
**caller "world" closure** that advances the caller's animation/timer state by a
`dt` and reports whether anything is still animating. The scene's job is to (a)
feed a fixed, reproducible `dt`, (b) re-render after each step so layout/paint and
`FrameProfile` reflect the new values, and (c) enforce a hard cap so a never
settling animation cannot hang the test.

Proposed additions to `impl TestScene` (names chosen to sit beside `settle`):

```text
/// Advance caller-held animation/time by exactly `dt`, run the world closure
/// once, then re-render. Returns the frame snapshot. One fixed step; never
/// reads the wall clock.
pub fn advance(&mut self, dt: Duration, world: impl FnMut(Duration) -> bool) -> SceneSnapshot

/// Repeatedly advance by fixed `step` until `world` reports settled (returns
/// false) OR the accumulated time reaches `max`. Returns `true` iff it settled
/// within the cap, `false` if the cap was hit first (never hangs).
pub fn advance_until_idle(&mut self, step: Duration, max: Duration,
                          world: impl FnMut(Duration) -> bool) -> bool

/// Advance by fixed `step` until `predicate(&SceneSnapshot)` holds OR `max` is
/// reached. Returns `true` iff the predicate held within the cap.
pub fn advance_until(&mut self, step: Duration, max: Duration,
                     predicate: impl FnMut(&SceneSnapshot) -> bool,
                     world: impl FnMut(Duration) -> bool) -> bool
```

Contract of the `world` closure: `FnMut(Duration) -> bool`. The harness calls it
with the step `dt`; the caller ticks its own `Animatable`s / `AnimationClock` /
`TimerScheduler` by that `dt` and returns `true` while anything is still running
(the natural OR of `Animatable::is_running()` / `AnimationClock::has_active()`).
Returning `false` means "idle", which lets the bounded drivers stop early exactly
like `settle` stops on a zero-work frame.

Decisions:

- **Fixed vs. caller-chosen step: recommend caller-chosen step, fixed within a
  run.** `advance` takes the exact `dt`. The drivers take an explicit `step` that
  is applied identically every sub-step (no variable/remainder stepping). This
  matches Flutter's `pump(duration)` (caller chooses) while keeping each run's
  sub-steps uniform for reproducibility. A common default of
  `Duration::from_nanos(16_666_667)` (~1/60 s) can be shown in docs, but the API
  does not hard-code it, so caret-blink or slow timers can use larger steps
  without thousands of iterations.
- **`max` is a wall-free time cap, plus an internal frame-count guard.** The
  driver stops when `accumulated >= max`. It also carries an internal hard
  iteration ceiling (`max / step`, clamped to a sane maximum such as 100_000)
  so a pathological `step` of `Duration::ZERO` cannot spin forever. If `step`
  is zero the driver treats it as a misuse and returns `false` immediately
  rather than looping (no panic in a library/test hot path, per AGENTS.md).
- **Why a closure rather than scene-owned animations:** keeps the change additive
  and tiny, imposes nothing on `AstraApp`, and matches every existing usage where
  the caller already owns the `Animatable` (settings_panel example, cookbook #4,
  getting-started). See section 4 for the rejected alternative.

---

## 3. Determinism: how `Duration` maps to the `f32` seconds the clock expects

- `Animatable::tick` and `AnimationClock::tick` take `dt: f32` seconds;
  `TimerScheduler` takes `Instant`. The harness converts each fixed step once:
  `let dt_secs = dt.as_secs_f32();` passed to the `world` closure as the
  `Duration` (the caller decides whether to call `.as_secs_f32()` for springs or
  add the `Duration` to a virtual `Instant` for timers). The harness itself does
  **not** convert; it passes the exact `Duration` through so the caller controls
  the mapping. This avoids any f32 rounding happening inside the harness and
  keeps one conversion site per concern.
- Reproducibility rules the harness guarantees:
  1. No wall-clock reads during stepping. The only `Instant::now()` in the whole
     feature is captured once (if the timer virtual-clock helper of section 5c is
     added) at scene construction, never inside a step.
  2. Every sub-step uses the identical `step` value; no accumulation of float
     remainder, no variable dt.
  3. The underlying spring integrator already sub-divides any `dt` into fixed
     240 Hz substeps with a hard cap (section 1b), so the same `step` sequence
     yields byte-identical spring values across machines and runs.
- The drivers accumulate elapsed time as `Duration` (integer nanos), not f32, so
  the `max` comparison is exact and not subject to float drift.

---

## 4. Scope boundary (decision + justification)

**Recommended: smallest additive change. `TestScene` drives caller-held
animations/timers via the `world` closure. Do NOT add an animation clock to
`AstraApp` or `DeclarativeHost`.**

Rationale:

- `AstraApp` has no notion of time today and nothing in the pipeline consumes a
  clock (section 1a). Adding an owned `AnimationClock`/`TimerScheduler` to
  `AstraApp` would require deciding how animated values flow back into reactive
  state / retained nodes and a per-frame tick in `render_frame` — a full
  animation-runtime integration, explicitly out of scope ("Do not turn this into
  a full animation-runtime rewrite").
- Every current animation user already owns its `Animatable`. The closure form
  matches that reality and makes those exact usages testable with zero runtime
  change. It is also fully reversible: it is additive test-only API.

**Rejected alternative A — opt-in clock hook on `DeclarativeHost`.** Add an
optional `AnimationClock` to the host plus `host.advance(dt)`. Rejected because
nothing reads host-owned animation values yet, so the clock would animate numbers
that never reach the view; it implies the larger integration the task forbids.

**Rejected alternative B — scene owns an `AnimationClock`.** Same problem: the
scene would own springs whose values no view binds to. The closure lets the
caller bind spring output into the view it passes to `render`, which is what a
real test needs.

If a future task does integrate an owned clock into `AstraApp`, these
closure-based methods remain valid and can gain a convenience overload; nothing
here blocks that. No part of this plan is irreversible.

### 4d. Idle / zero-work guarantee

Once animations settle, further stepping must do zero layout/paint work,
consistent with the framework's zero-idle-CPU claim. Specify and assert it:

- After the `world` closure returns `false` (idle), a subsequent `advance` must
  produce a `SceneSnapshot` whose `profile.nodes_repainted == 0` and
  `profile.layouts_recomputed == 0` (same signal `settle` uses). This holds
  because re-render goes through `host.refresh`, which only repaints dirty nodes,
  and an idle `world` dirties nothing.
- The test (section 7) asserts exactly this: step once past settle and assert
  both counters are `0`. `advance_until_idle` returning `true` means it reached
  this state within the cap.

---

## 5. File-by-file change map

All within the `astra` crate + docs. `testing.rs` is ~239 lines; the new methods
+ docs would push it past the 500-line limit only if tests live in the same file.
Keep `testing.rs` under 500 by putting the time API there and the **tests in a
separate integration test file** (tests already live under
`crates/astra/tests/`), not inline.

| File | Change | Est. size impact |
|---|---|---|
| `crates/astra/src/testing.rs` | Add `use std::time::Duration;`. Add `advance`, `advance_until_idle`, `advance_until` to `impl TestScene`, each with a rustdoc example (kept short; heavy examples live in the cookbook/tests). Reuse the existing `self.host.refresh(self.constraints)` + `self.capture(profile)` path exactly as `settle`/`resize` do. | +~70-90 lines (stays well under 500; file ~320-330 after) |
| `crates/astra/src/testing.rs` (optional, 5c) | Add a tiny virtual-clock helper only if the timer test needs it: a `now()` accessor returning a scene-held `Instant` base advanced by `advance*`. If kept, store `virtual_now: Instant` on `TestScene` and pass it to the `world` closure via a second signature, OR keep timers fully caller-side (see 5c decision). | +~15 lines if included |
| `crates/astra/tests/animation_time_stepping.rs` (new) | Integration tests (section 7). Headless, uses `TestScene` + `astra::animation` + `TimerScheduler`. New file keeps `testing.rs` small and matches the existing `tests/` convention (e.g. `tests/split_pane.rs`, `tests/lazy_lists.rs`). | new file, ~120-160 lines |
| `docs/COOKBOOK.md` | Add recipe **#11 "Test an Animation Deterministically"** — a compiling doctest using `TestScene::advance_until_idle` to drive an `Animatable` spring to its target, then assert zero-work on the next step. | +~25 lines |
| `crates/astra-app/src/lib.rs` | No change needed: it already `include_str!`s `docs/COOKBOOK.md`, so the new recipe is picked up as a doctest automatically. Verify only. | 0 |
| `CHANGELOG.md` | One line under an Unreleased/added section describing the new `TestScene` time-stepping API (per the "CHANGELOG describes what the repo is" rule). | +~2 lines |

No changes to `crates/astra-animation/*` (primitives already expose everything
needed) or to `AstraApp`/`DeclarativeHost` (scope boundary, section 4).

### 5c. Timer-driving decision

Recommend keeping timers **fully caller-side** in the first cut: the `world`
closure owns a `TimerScheduler` and a virtual `Instant` base, advances its own
`now` by the step `Duration`, and calls `poll_due`. This needs **zero** new state
on `TestScene` and keeps the API to the three closure methods above. The timer
test (section 7) demonstrates this pattern. Only add the scene-held `virtual_now`
helper if a reviewer finds the caller-side bookkeeping too verbose; it is a
pure convenience and reversible.

---

## 6. Red -> green task breakdown

Each feature ends by running the full gate on Linux with the pinned toolchain and
`--locked`. Features are sequential (each builds on the prior).

- **FEAT-A — Environment baseline (chore).**
  Set the pinned env (`PATH`, `RUSTUP_TOOLCHAIN=1.92.0-...`,
  `CARGO_HOME=/tmp/cargo-home`, `CARGO_TARGET_DIR=/tmp/astra-target`). Run the
  full gate on unmodified `main` to confirm green:
  `cargo test --workspace --locked`, `cargo run -p astra --example counter
  --locked`, `cargo clippy --all-targets --locked -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked`.
  Acceptance: all four pass before any edit.

- **FEAT-B — Add the time API to `TestScene` + headless tests (feat).**
  1. In `crates/astra/src/testing.rs`, add `use std::time::Duration;` and the
     three methods (`advance`, `advance_until_idle`, `advance_until`) following
     the `settle` pattern: bounded loop, fixed `step`, re-render via
     `host.refresh` + `capture`, early-out when `world` returns `false` or
     predicate holds, hard cap via accumulated `Duration` and an internal
     iteration ceiling; zero-`step` returns `false` without looping. Short
     rustdoc example on each.
  2. Add `crates/astra/tests/animation_time_stepping.rs` with the four tests in
     section 7, reusing the existing spring/tween API
     (`Animatable::animate_to`, `SpringSpec::SMOOTH`, etc.) and `TimerScheduler`.
  3. Keep `testing.rs` under 500 lines (verify line count).
  Acceptance: `cargo test --workspace --locked` passes including the new file;
  each new method has a compiling rustdoc example; full gate green.

- **FEAT-C — Cookbook recipe #11 doctest + CHANGELOG (docs).**
  1. Add recipe #11 to `docs/COOKBOOK.md` (compiling `rust` block, blessed API).
  2. Add the CHANGELOG line.
  3. Confirm the doctest runs via `astra-app`:
     `cargo test --doc -p astra-app --locked`.
  Acceptance: `cargo test --doc -p astra-app` passes; full gate green
  (`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace` clean).

---

## 7. Tests (headless, in `crates/astra/tests/animation_time_stepping.rs`)

All reuse the existing spring/tween API and run without a window.

1. **Spring animates to target across bounded steps and reaches it.**
   Build an `Animatable::new(0.0)`; `animate_to(100.0, SpringSpec::SMOOTH)`. Bind
   its value into the view the scene renders (e.g. a width/offset). Call
   `scene.advance_until_idle(Duration::from_nanos(16_666_667),
   Duration::from_secs(5), world)` where `world` ticks the animatable by
   `dt.as_secs_f32()` and returns `anim.is_running()`. Assert the return is
   `true` (settled within cap) and the final value is within the spring's
   `visibility_threshold` of `100.0`. Assert it took more than one step (it
   genuinely animated, not snapped).

2. **Bounded driver returns true when settled, false (without hanging) when it
   cannot.** Positive: as in test 1, assert `true`. Negative: use a `world` that
   always returns `true` (a never settling animation). Call `advance_until_idle`
   with a small `max` (e.g. `Duration::from_millis(100)`) and assert it returns
   `false` and that the test completes (cap hit, no hang). Also assert a
   zero-`step` call returns `false` immediately.

3. **After settling, extra `advance` does zero work.** After test-1 settles,
   call `scene.advance(step, world)` once more (now `world` returns `false`) and
   assert `snapshot.profile.nodes_repainted == 0 &&
   snapshot.profile.layouts_recomputed == 0` (the idle/zero-work guarantee,
   section 4d).

4. **Caret-blink / timer-driven value changes deterministically across steps.**
   Hold a `TimerScheduler` and a virtual `Instant` base in the `world` closure;
   start a `Repeated` timer at, say, 500 ms that flips a shared `bool` (the caret
   visibility) via a counter. Drive with `advance` in fixed 250 ms steps and
   assert the bool toggles on exactly the expected steps and is identical across
   two independent runs (reproducibility). Assert the driver never consults the
   wall clock (by construction: only the virtual `Instant` base + accumulated
   `Duration` are used).

Each test asserts an observable outcome from the real
layout/paint/`FrameProfile` path, and test 3 specifically would fail if the
zero-work re-render regressed, so the tests exercise the new code rather than
restating constants.

---

## 8. Docs: COOKBOOK recipe #11 (doctest-compiled)

Add after recipe #10. Must compile as a doctest through `astra-app`. Sketch of
the intended content (final wording decided during implementation; it must
actually compile before being committed, per AGENTS.md):

```text
## 11. Test an Animation Deterministically

use astra::prelude::*;
use astra::testing::TestScene;
use astra::animation::{Animatable, SpringSpec};
use std::time::Duration;

let mut scene = TestScene::new(Constraints { max_width: 240., max_height: 80. });
let mut offset = Animatable::new(40.0_f32);
offset.animate_to(0.0, SpringSpec::SNAPPY);

// Fixed 1/60 s steps, hard 2 s cap: a running animation can never hang the test.
let settled = scene.advance_until_idle(
    Duration::from_nanos(16_666_667),
    Duration::from_secs(2),
    |dt| { offset.tick(dt.as_secs_f32()) },
);
assert!(settled);                       // reached its target within the cap
assert!(offset.get().abs() < 0.01);     // rests at 0

// Once idle, stepping again does zero layout/paint work (zero idle CPU).
let frame = scene.advance(Duration::from_nanos(16_666_667), |dt| offset.tick(dt.as_secs_f32()));
assert_eq!(frame.profile.nodes_repainted, 0);
assert_eq!(frame.profile.layouts_recomputed, 0);
```

Prose after the block: explain that the caller owns the `Animatable`, the scene
feeds a fixed `dt` and re-renders, and the cap guarantees termination. One line
noting `advance_until(step, max, predicate, world)` for asserting on a frame
condition rather than idleness.

---

## 9. Risks / open questions (each with a recommended default)

1. **Closure signature ergonomics — `FnMut(Duration) -> bool`.** A caller with
   several animatables must OR their `is_running()` flags. *Default:* keep the
   single-closure form; document the OR pattern in the cookbook. Reversible; a
   future helper trait can wrap it. Not irreversible.
2. **Timer virtual clock vs. scene-owned `now`.** Keeping timers caller-side
   (section 5c) means the test does its own `Instant` bookkeeping. *Default:*
   caller-side first; add a scene `virtual_now` helper only if review finds it
   verbose. Additive either way.
3. **Choice of default step in docs (~1/60 s).** Could mislead readers into
   thinking it is required. *Default:* show it but state clearly the step is
   caller-chosen and larger steps suit slow timers/caret blink.
4. **`testing.rs` size.** Adding methods nears but stays under 500 lines; tests
   live in a separate file to protect the limit. *Default:* if `testing.rs`
   approaches the limit, split the time API into a child module
   (`src/testing/time.rs`) with a `pub use`, consistent with the folder-grouping
   rule. No API change.
5. **`advance_until` predicate re-render timing.** The predicate must see the
   snapshot *after* the step's re-render. *Default:* evaluate the predicate on
   the freshly captured `SceneSnapshot` each iteration (same object returned by
   `advance`).
6. **Internal iteration ceiling value.** `max/step` plus an absolute clamp. If
   the clamp is too low a legitimate long-but-bounded test could stop early.
   *Default:* clamp high (e.g. 100_000) and make `max` the primary bound; the
   ceiling only guards against zero/sub-nanosecond steps.

**Irreversibility:** none. The entire feature is additive, test-only API plus a
doctest and a changelog line. Nothing in `AstraApp`, the animation crate, or any
shipping runtime path changes. The maintainer-away default is: proceed as
specified above.

---

## 10. Verification (the gate, Linux, pinned toolchain, `--locked`)

```
export PATH="$HOME/.cargo/bin:$PATH" \
  RUSTUP_TOOLCHAIN=1.92.0-x86_64-unknown-linux-gnu \
  CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/astra-target
cargo test --workspace --locked \
  && cargo run -p astra --example counter --locked \
  && cargo clippy --all-targets --locked -- -D warnings \
  && RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace --locked
```

Plus `cargo test --doc -p astra-app --locked` to confirm the new cookbook recipe
compiles and passes.
