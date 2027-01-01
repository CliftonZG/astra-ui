//! Wake the event loop from a background thread and bridge runtime window/theme state.
//!
//! The loop sleeps until the OS delivers input (`ControlFlow::Wait`), so data arriving on a
//! socket or worker thread would otherwise stay invisible until the next click.

use astra_style_layout::ThemeTokens;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use winit::event_loop::EventLoopProxy;

static PROXY: OnceLock<EventLoopProxy<()>> = OnceLock::new();
static PENDING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static WINDOW_SIZE: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    static CURSOR_POS: Cell<(f32, f32)> = const { Cell::new((0.0, 0.0)) };
    /// A theme the build closure asked the app to switch to, applied before the next frame.
    static PENDING_THEME: RefCell<Option<ThemeTokens>> = const { RefCell::new(None) };
    /// Seconds since the app started, set before each build, so a view can animate off real
    /// elapsed time (see `frame_time`).
    static FRAME_TIME: Cell<f32> = const { Cell::new(0.0) };
    /// Set by `request_animation_frame` during a build; the loop keeps drawing while it is true.
    static WANT_FRAME: Cell<bool> = const { Cell::new(false) };
}

/// Seconds elapsed since the app started, sampled once per frame. `0.0` outside a `run_app` build.
/// Drive time-based animation off this: compute a tween from `frame_time()` and call
/// [`request_animation_frame`] while it is still running.
#[must_use]
pub fn frame_time() -> f32 {
    FRAME_TIME.with(Cell::get)
}

/// Ask the managed app to draw another frame after this one, for animation. Call it from the build
/// closure every frame an animation is still moving; stop calling it when the animation settles and
/// the app goes back to drawing only on input or data. No-op outside a `run_app` process.
pub fn request_animation_frame() {
    WANT_FRAME.with(|f| f.set(true));
}

pub(crate) fn set_frame_time(secs: f32) {
    FRAME_TIME.with(|t| t.set(secs));
}

/// Set the value [`frame_time`] returns, for headless tests that drive time-based animation.
///
/// The managed app overwrites the clock from the real elapsed time before each `run_app`
/// build, so outside `run_app` (in a `TestScene` or a unit test) the clock is frozen at `0.0`
/// with no way to move it. This lets a test stamp "now", advance it, and re-render so a view
/// built on [`frame_time`] animates deterministically. `#[doc(hidden)]` and named `_for_test`
/// because it has no use in a running app; it is always compiled so tests in dependent crates
/// (which cannot see this crate's `cfg(test)` items) can call it across the crate boundary.
#[doc(hidden)]
pub fn set_frame_time_for_test(secs: f32) {
    set_frame_time(secs);
}

pub(crate) fn take_want_frame() -> bool {
    WANT_FRAME.with(|f| f.replace(false))
}

pub(crate) fn install(proxy: EventLoopProxy<()>) {
    let _ = PROXY.set(proxy);
}

pub(crate) fn consumed() {
    PENDING.store(false, Ordering::SeqCst);
}

/// Ask the running app to rebuild and repaint. Safe to call from any thread; calls made before
/// the next frame are coalesced. A no-op when no app is running.
pub fn wake() {
    if let Some(proxy) = PROXY.get() {
        if !PENDING.swap(true, Ordering::SeqCst) {
            let _ = proxy.send_event(());
        }
    }
}

/// Request a theme change from application code (e.g. inside the `run_app` build closure or a
/// click handler). The managed app applies it before the next frame, so widget painting — not
/// just your explicitly-colored views — follows the new theme. No-op outside a `run_app` process.
pub fn set_app_theme(theme: ThemeTokens) {
    PENDING_THEME.with(|cell| *cell.borrow_mut() = Some(theme));
}

/// Logical size of the window being built, for layouts that need explicit extents. `(0, 0)`
/// outside a `run_app` build.
#[must_use]
pub fn window_size() -> (f32, f32) {
    WINDOW_SIZE.with(Cell::get)
}

pub(crate) fn set_window_size(size: (f32, f32)) {
    WINDOW_SIZE.with(|cell| cell.set(size));
}

/// Logical cursor position `(x, y)` inside the window. `(0, 0)` outside a `run_app` build.
#[must_use]
pub fn cursor_pos() -> (f32, f32) {
    CURSOR_POS.with(Cell::get)
}

pub(crate) fn set_cursor_pos(pos: (f32, f32)) {
    CURSOR_POS.with(|cell| cell.set(pos));
}

pub(crate) fn take_pending_theme() -> Option<ThemeTokens> {
    PENDING_THEME.with(|cell| cell.borrow_mut().take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_theme_is_set_and_taken_once() {
        assert!(take_pending_theme().is_none());
        set_app_theme(ThemeTokens::light());
        let taken = take_pending_theme();
        assert!(taken.is_some(), "the requested theme should be pending");
        assert_eq!(taken.unwrap().mode, ThemeTokens::light().mode);
        assert!(take_pending_theme().is_none());
    }

    #[test]
    fn latest_request_wins_before_the_frame_consumes_it() {
        set_app_theme(ThemeTokens::dark());
        set_app_theme(ThemeTokens::light());
        assert_eq!(
            take_pending_theme().unwrap().mode,
            ThemeTokens::light().mode
        );
    }
}
