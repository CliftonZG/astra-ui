//! Non-blocking single-slot coalescing frame mailbox and bounded command queue.
//!
//! Both primitives enforce the non-blocking UI/event loop rule:
//! - Frame delivery overwrites stale unconsumed frames instead of growing an
//!   unbounded queue.
//! - Rapid control commands (`SeekMs`, `SetVolume`) coalesce in place so a
//!   background decoder worker never falls behind during scrub drags.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use crate::types::{BackendCommand, NativeVideoFrame};

/// Single-slot non-blocking frame mailbox shared between a decoder worker and the UI thread.
///
/// Publishing a new frame while a previous frame is still unread replaces the
/// older frame and increments the dropped-frame counter.
#[derive(Debug, Default)]
pub struct CoalescingFrameMailbox {
    slot: Mutex<Option<NativeVideoFrame>>,
    published: AtomicU64,
    consumed: AtomicU64,
    dropped: AtomicU64,
}

impl CoalescingFrameMailbox {
    /// Creates an empty mailbox.
    pub fn new() -> Self {
        Self::default()
    }

    /// Publishes `frame` into the single slot, overwriting any unconsumed frame.
    ///
    /// Returns `true` if an older unread frame was overwritten (dropped).
    pub fn publish(&self, frame: NativeVideoFrame) -> bool {
        let replaced = match self.slot.lock() {
            Ok(mut guard) => guard.replace(frame).is_some(),
            Err(poisoned) => poisoned.into_inner().replace(frame).is_some(),
        };
        self.published.fetch_add(1, Ordering::Relaxed);
        if replaced {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        replaced
    }

    /// Takes the latest frame if one is available without blocking.
    pub fn take(&self) -> Option<NativeVideoFrame> {
        let frame = match self.slot.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if frame.is_some() {
            self.consumed.fetch_add(1, Ordering::Relaxed);
        }
        frame
    }

    /// Clears any pending unread frame (e.g. on seek or stop).
    pub fn clear(&self) {
        match self.slot.lock() {
            Ok(mut guard) => {
                *guard = None;
            }
            Err(poisoned) => {
                *poisoned.into_inner() = None;
            }
        }
    }

    /// Resets telemetry counters (typically when opening a new source).
    pub fn reset_counters(&self) {
        self.published.store(0, Ordering::Relaxed);
        self.consumed.store(0, Ordering::Relaxed);
        self.dropped.store(0, Ordering::Relaxed);
    }

    /// Total frames published to this mailbox.
    pub fn published_count(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }

    /// Total frames consumed by the UI thread.
    pub fn consumed_count(&self) -> u64 {
        self.consumed.load(Ordering::Relaxed)
    }

    /// Total frames overwritten before the UI thread polled them.
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

/// Bounded, coalescing command queue with a condition-variable wake signal.
///
/// Consecutive `SeekMs` or `SetVolume` commands collapse into the newest value
/// so rapid scrubbing or slider drags never flood a native media pipeline.
#[derive(Debug)]
pub struct CoalescingCommandQueue {
    queue: Mutex<VecDeque<BackendCommand>>,
    wake: Condvar,
    shutdown: AtomicBool,
    capacity: usize,
}

impl CoalescingCommandQueue {
    /// Creates a command queue bounded to `capacity` entries (clamped to >= 4).
    pub fn new(capacity: usize) -> Self {
        Self {
            queue: Mutex::new(VecDeque::with_capacity(capacity.max(4))),
            wake: Condvar::new(),
            shutdown: AtomicBool::new(false),
            capacity: capacity.max(4),
        }
    }

    /// Enqueues a command without blocking and wakes any waiting worker thread.
    pub fn push(&self, cmd: BackendCommand) {
        let mut guard = match self.queue.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        coalesce_or_push(&mut guard, cmd, self.capacity);
        drop(guard);
        self.wake.notify_one();
    }

    /// Drains all currently queued commands without blocking.
    pub fn drain_now(&self) -> Vec<BackendCommand> {
        let mut guard = match self.queue.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.drain(..).collect()
    }

    /// Waits on a worker thread until commands arrive, `timeout` elapses, or shutdown is signaled.
    ///
    /// Only worker threads should call this method; never call it on a UI thread.
    pub fn wait_and_drain(&self, timeout: Duration) -> Vec<BackendCommand> {
        let guard = match self.queue.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !guard.is_empty() || self.shutdown.load(Ordering::Acquire) {
            let mut guard = guard;
            return guard.drain(..).collect();
        }
        let mut guard = match self.wake.wait_timeout(guard, timeout) {
            Ok((g, _)) => g,
            Err(poisoned) => poisoned.into_inner().0,
        };
        guard.drain(..).collect()
    }

    /// Signals shutdown and wakes any blocked worker thread immediately.
    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    /// Returns `true` once [`request_shutdown`](Self::request_shutdown) has been called.
    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Acquire)
    }

    /// Returns the number of queued commands currently pending.
    pub fn len(&self) -> usize {
        match self.queue.lock() {
            Ok(g) => g.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }

    /// Returns `true` when no commands are queued.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn coalesce_or_push(queue: &mut VecDeque<BackendCommand>, cmd: BackendCommand, capacity: usize) {
    match (&cmd, queue.back_mut()) {
        (BackendCommand::SeekMs(new_pos), Some(BackendCommand::SeekMs(prev))) => {
            *prev = *new_pos;
            return;
        }
        (BackendCommand::SetVolume(new_vol), Some(BackendCommand::SetVolume(prev))) => {
            *prev = *new_vol;
            return;
        }
        (BackendCommand::SetMuted(new_muted), Some(BackendCommand::SetMuted(prev))) => {
            *prev = *new_muted;
            return;
        }
        (BackendCommand::SetLooping(new_loop), Some(BackendCommand::SetLooping(prev))) => {
            *prev = *new_loop;
            return;
        }
        _ => {}
    }
    if queue.len() >= capacity {
        queue.pop_front();
    }
    queue.push_back(cmd);
}
