//! Wake the event loop from a background thread.
//!
//! The loop sleeps until the OS delivers input (`ControlFlow::Wait`), so data arriving on a
//! socket or worker thread would otherwise stay invisible until the next click.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use winit::event_loop::EventLoopProxy;

static PROXY: OnceLock<EventLoopProxy<()>> = OnceLock::new();
static PENDING: AtomicBool = AtomicBool::new(false);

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
