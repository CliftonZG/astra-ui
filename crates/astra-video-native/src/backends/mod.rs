//! OS-native video decoder backends and the cross-platform software fallback.

pub mod android;
pub mod apple;
pub mod fallback;
pub mod linux;
pub mod web;
pub mod windows;

pub use android::{
    AHardwareBufferDescriptor, AndroidBufferFormat, JniSurfaceTextureBridge, MediaCodecBackend,
};
pub use apple::{AvFoundationBackend, CvPixelBufferFormat, IoSurfaceDescriptor};
pub use fallback::SoftwareFallbackBackend;
pub use linux::{
    DmaBufDescriptor, DmaBufGuard, DrmFourcc, DrmOverlayDescriptor, GStreamerBackend,
    LinuxVideoPipelineKind, V4l2M2mConfig,
};
pub use web::{WebExternalImageDescriptor, WebVideoBackend, WebVideoMode};
pub use windows::{DxgiFormat, DxgiSurfaceDescriptor, MediaFoundationBackend};

use crate::mailbox::{CoalescingCommandQueue, CoalescingFrameMailbox};
use crate::types::{
    BackendCommand, NativeSurfaceHandle, NativeVideoError, NativeVideoFrame, NativeVideoSource,
    PlaybackSnapshot, PlaybackState,
};

/// Shared non-blocking playback state, command queue, and frame mailbox used by
/// OS-native backend adapters.
#[derive(Debug)]
pub(crate) struct NativeBackendCore {
    pub(crate) commands: CoalescingCommandQueue,
    pub(crate) mailbox: CoalescingFrameMailbox,
    pub(crate) snapshot: PlaybackSnapshot,
    pub(crate) source: Option<NativeVideoSource>,
    pub(crate) next_sequence: u64,
}

impl NativeBackendCore {
    pub(crate) fn new(command_capacity: usize) -> Self {
        Self {
            commands: CoalescingCommandQueue::new(command_capacity),
            mailbox: CoalescingFrameMailbox::new(),
            snapshot: PlaybackSnapshot::default(),
            source: None,
            next_sequence: 1,
        }
    }

    pub(crate) fn open(&mut self, source: NativeVideoSource) -> Result<(), NativeVideoError> {
        source.validate()?;
        let (width, height, duration_ms) = match &source {
            NativeVideoSource::Procedural {
                width,
                height,
                duration_ms,
                ..
            } => (*width, *height, *duration_ms),
            NativeVideoSource::FilePath(_) | NativeVideoSource::Url(_) => (0, 0, 0),
        };
        self.mailbox.clear();
        self.mailbox.reset_counters();
        self.source = Some(source.clone());
        self.snapshot.state = PlaybackState::Paused;
        self.snapshot.position_ms = 0;
        self.snapshot.duration_ms = duration_ms;
        self.snapshot.buffered_ms = duration_ms;
        self.snapshot.width = width;
        self.snapshot.height = height;
        self.snapshot.frames_decoded = 0;
        self.snapshot.frames_dropped = 0;
        self.commands.push(BackendCommand::Open(source));
        Ok(())
    }

    pub(crate) fn play(&mut self) -> Result<(), NativeVideoError> {
        if self.source.is_none() {
            return Err(NativeVideoError::NotOpen);
        }
        self.snapshot.state = PlaybackState::Playing;
        self.commands.push(BackendCommand::Play);
        Ok(())
    }

    pub(crate) fn pause(&mut self) -> Result<(), NativeVideoError> {
        if self.source.is_none() {
            return Err(NativeVideoError::NotOpen);
        }
        self.snapshot.state = PlaybackState::Paused;
        self.commands.push(BackendCommand::Pause);
        Ok(())
    }

    pub(crate) fn seek_ms(&mut self, position_ms: u64) -> Result<(), NativeVideoError> {
        if self.source.is_none() {
            return Err(NativeVideoError::NotOpen);
        }
        let clamped = if self.snapshot.duration_ms > 0 {
            position_ms.min(self.snapshot.duration_ms)
        } else {
            position_ms
        };
        self.snapshot.position_ms = clamped;
        self.mailbox.clear();
        self.commands.push(BackendCommand::SeekMs(clamped));
        Ok(())
    }

    pub(crate) fn set_volume(&mut self, volume: f32) -> Result<(), NativeVideoError> {
        let clamped = volume.clamp(0.0, 1.0);
        self.snapshot.volume = clamped;
        self.commands.push(BackendCommand::SetVolume(clamped));
        Ok(())
    }

    pub(crate) fn set_muted(&mut self, muted: bool) -> Result<(), NativeVideoError> {
        self.snapshot.muted = muted;
        self.commands.push(BackendCommand::SetMuted(muted));
        Ok(())
    }

    pub(crate) fn set_looping(&mut self, looping: bool) -> Result<(), NativeVideoError> {
        self.snapshot.looping = looping;
        self.commands.push(BackendCommand::SetLooping(looping));
        Ok(())
    }

    pub(crate) fn stop(&mut self) -> Result<(), NativeVideoError> {
        self.mailbox.clear();
        self.source = None;
        self.snapshot.state = PlaybackState::Idle;
        self.snapshot.position_ms = 0;
        self.commands.push(BackendCommand::Stop);
        Ok(())
    }

    pub(crate) fn publish_surface_frame(
        &mut self,
        pts_ms: u64,
        duration_ms: u64,
        width: u32,
        height: u32,
        surface: NativeSurfaceHandle,
    ) -> bool {
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        self.snapshot.width = width;
        self.snapshot.height = height;
        self.snapshot.position_ms = pts_ms;
        let dropped = self.mailbox.publish(NativeVideoFrame {
            pts_ms,
            duration_ms,
            width,
            height,
            sequence,
            surface,
        });
        self.snapshot.frames_decoded = self.mailbox.published_count();
        self.snapshot.frames_dropped = self.mailbox.dropped_count();
        dropped
    }

    pub(crate) fn poll_frame(&mut self) -> Option<NativeVideoFrame> {
        self.mailbox.take()
    }

    pub(crate) fn snapshot(&self) -> PlaybackSnapshot {
        let mut snap = self.snapshot.clone();
        snap.frames_decoded = self.mailbox.published_count();
        snap.frames_dropped = self.mailbox.dropped_count();
        snap
    }
}
