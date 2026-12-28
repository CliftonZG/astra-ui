//! Non-blocking single-slot coalescing video frame mailbox.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use astra_render::PendingVideoFrame;

/// Counters describing mailbox throughput and coalesced drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MailboxStats {
    /// Total frames published into the mailbox.
    pub published: u64,
    /// Total frames consumed by the UI/render loop.
    pub consumed: u64,
    /// Unconsumed frames overwritten by a newer frame before the UI took them.
    pub dropped: u64,
    /// Monotonically increasing sequence number incremented on every publish.
    pub generation: u64,
}

struct MailboxInner {
    slot: Mutex<Option<PendingVideoFrame>>,
    has_frame: AtomicBool,
    published: AtomicU64,
    consumed: AtomicU64,
    dropped: AtomicU64,
    generation: AtomicU64,
}

/// Thread-safe, non-blocking single-slot coalescing mailbox between a decoder worker and UI thread.
///
/// Producers publish decoded frames with [`Self::publish`], overwriting any stale unconsumed
/// frame so memory stays bounded to a single frame. The UI thread consumes with [`Self::take`]
/// (or [`Self::try_take`]), which uses a fast atomic check plus `try_lock` and never blocks.
#[derive(Clone)]
pub struct VideoFrameMailbox {
    inner: Arc<MailboxInner>,
}

impl Default for VideoFrameMailbox {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoFrameMailbox {
    /// Creates an empty single-slot frame mailbox.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(MailboxInner {
                slot: Mutex::new(None),
                has_frame: AtomicBool::new(false),
                published: AtomicU64::new(0),
                consumed: AtomicU64::new(0),
                dropped: AtomicU64::new(0),
                generation: AtomicU64::new(0),
            }),
        }
    }

    /// Publishes `frame` into the single slot, overwriting any stale unconsumed frame.
    ///
    /// Returns `true` if a previous unconsumed frame was overwritten (dropped).
    pub fn publish(&self, frame: PendingVideoFrame) -> bool {
        let mut guard = match self.inner.slot.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let overwritten = guard.replace(frame).is_some();
        self.inner.has_frame.store(true, Ordering::Release);
        self.inner.published.fetch_add(1, Ordering::Relaxed);
        self.inner.generation.fetch_add(1, Ordering::Release);
        if overwritten {
            self.inner.dropped.fetch_add(1, Ordering::Relaxed);
        }
        overwritten
    }

    /// Non-blocking check for whether a frame is currently waiting in the mailbox.
    #[must_use]
    pub fn has_pending(&self) -> bool {
        self.inner.has_frame.load(Ordering::Acquire)
    }

    /// Non-blocking take of the latest pending frame for the UI thread.
    ///
    /// Never blocks: returns `None` immediately if empty or if a producer is mid-swap.
    #[must_use]
    pub fn try_take(&self) -> Option<PendingVideoFrame> {
        if !self.has_pending() {
            return None;
        }
        let mut guard = self.inner.slot.try_lock().ok()?;
        let frame = guard.take();
        self.inner.has_frame.store(false, Ordering::Release);
        if frame.is_some() {
            self.inner.consumed.fetch_add(1, Ordering::Relaxed);
        }
        frame
    }

    /// Alias for [`Self::try_take`] guaranteeing the UI thread never blocks.
    #[must_use]
    pub fn take(&self) -> Option<PendingVideoFrame> {
        self.try_take()
    }

    /// Clears any unconsumed frame from the mailbox without blocking if contended.
    pub fn clear(&self) {
        if let Ok(mut guard) = self.inner.slot.try_lock() {
            if guard.take().is_some() {
                self.inner.dropped.fetch_add(1, Ordering::Relaxed);
            }
            self.inner.has_frame.store(false, Ordering::Release);
        }
    }

    /// Returns a snapshot of mailbox throughput and drop counters.
    #[must_use]
    pub fn stats(&self) -> MailboxStats {
        MailboxStats {
            published: self.inner.published.load(Ordering::Relaxed),
            consumed: self.inner.consumed.load(Ordering::Relaxed),
            dropped: self.inner.dropped.load(Ordering::Relaxed),
            generation: self.inner.generation.load(Ordering::Acquire),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{VideoPixelFormat, VideoPlanes};

    fn dummy_frame(pts_ms: u64) -> PendingVideoFrame {
        PendingVideoFrame {
            surface_id: 1,
            width: 2,
            height: 2,
            format: VideoPixelFormat::Rgba8,
            pts_ms,
            planes: VideoPlanes::Rgba8 {
                data: vec![pts_ms as u8; 16],
                stride: 8,
            },
        }
    }

    #[test]
    fn mailbox_coalesces_stale_frames_and_tracks_stats() {
        let mailbox = VideoFrameMailbox::new();
        assert!(!mailbox.has_pending());
        assert!(mailbox.take().is_none());

        assert!(!mailbox.publish(dummy_frame(16)));
        assert!(mailbox.publish(dummy_frame(33)));
        assert!(mailbox.publish(dummy_frame(50)));
        assert!(mailbox.has_pending());

        let taken = mailbox.take().expect("latest frame");
        assert_eq!(taken.pts_ms, 50);
        assert!(!mailbox.has_pending());
        assert!(mailbox.take().is_none());

        let stats = mailbox.stats();
        assert_eq!(stats.published, 3);
        assert_eq!(stats.consumed, 1);
        assert_eq!(stats.dropped, 2);
        assert_eq!(stats.generation, 3);
    }
}
