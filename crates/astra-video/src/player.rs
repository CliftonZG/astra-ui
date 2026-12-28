//! Reactive UI-thread [`VideoController`] and [`VideoPlayer`] coordinating playback,
//! [`VideoFrameMailbox`], [`VideoClock`], and non-blocking frame submission to `astra-render`.

use astra_reactive::{ReactiveRuntime, Signal};
use astra_render::{
    allocate_video_surface_id, submit_video_frame, DrawCommand, PendingVideoFrame, Rect, VideoFit,
};

use crate::backend::VideoBackend;
use crate::clock::{ClockDecision, VideoClock};
use crate::mailbox::VideoFrameMailbox;
use crate::types::{PlaybackSnapshot, PlaybackState, VideoCapabilities, VideoError, VideoSource};

/// UI-thread controller coordinating a [`VideoBackend`], [`VideoFrameMailbox`], [`VideoClock`],
/// optional reactive [`Signal<PlaybackSnapshot>`], and `astra_render::submit_video_frame`.
///
/// All UI-facing operations are non-blocking. Decoder workers can push frames into
/// [`Self::mailbox`] from any thread while the UI thread calls [`Self::tick`] once per frame.
pub struct VideoController {
    surface_id: u64,
    backend: Box<dyn VideoBackend>,
    mailbox: VideoFrameMailbox,
    clock: VideoClock,
    sync_to_clock: bool,
    snapshot_signal: Option<Signal<PlaybackSnapshot>>,
    last_snapshot: PlaybackSnapshot,
}

impl VideoController {
    /// Creates a standalone controller with a freshly allocated `astra-render` surface ID.
    #[must_use]
    pub fn new(backend: impl VideoBackend + 'static) -> Self {
        Self::with_surface_and_mailbox(
            allocate_video_surface_id(),
            backend,
            VideoFrameMailbox::new(),
            None,
        )
    }

    /// Creates a controller bound to an [`astra_reactive::ReactiveRuntime`] so UI views
    /// can subscribe to fine-grained [`PlaybackSnapshot`] updates via [`Self::snapshot_signal`].
    #[must_use]
    pub fn with_runtime(rt: &ReactiveRuntime, backend: impl VideoBackend + 'static) -> Self {
        let initial = backend.snapshot();
        let sig = Signal::new(rt, initial);
        Self::with_surface_and_mailbox(
            allocate_video_surface_id(),
            backend,
            VideoFrameMailbox::new(),
            Some(sig),
        )
    }

    /// Creates a controller with an explicit `surface_id` and shared [`VideoFrameMailbox`]
    /// (for background worker backends).
    #[must_use]
    pub fn with_surface_and_mailbox(
        surface_id: u64,
        backend: impl VideoBackend + 'static,
        mailbox: VideoFrameMailbox,
        snapshot_signal: Option<Signal<PlaybackSnapshot>>,
    ) -> Self {
        let last_snapshot = backend.snapshot();
        Self {
            surface_id,
            backend: Box::new(backend),
            mailbox,
            clock: VideoClock::new(),
            sync_to_clock: false,
            snapshot_signal,
            last_snapshot,
        }
    }

    /// Returns the globally unique `astra-render` video surface ID owned by this controller.
    #[must_use]
    pub const fn surface_id(&self) -> u64 {
        self.surface_id
    }

    /// Returns a clone of the shared non-blocking frame mailbox for producer threads.
    #[must_use]
    pub fn mailbox(&self) -> VideoFrameMailbox {
        self.mailbox.clone()
    }

    /// Returns the reactive snapshot signal if constructed with [`Self::with_runtime`].
    #[must_use]
    pub fn snapshot_signal(&self) -> Option<Signal<PlaybackSnapshot>> {
        self.snapshot_signal.clone()
    }

    /// Returns the latest playback snapshot without locking.
    #[must_use]
    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.last_snapshot.clone()
    }

    /// Returns backend capabilities.
    #[must_use]
    pub fn capabilities(&self) -> VideoCapabilities {
        self.backend.capabilities()
    }

    /// Enables or disables audio-master [`VideoClock`] gating inside [`Self::tick`].
    pub fn set_clock_sync(&mut self, enabled: bool) {
        self.sync_to_clock = enabled;
    }

    /// Returns a shared reference to the A/V sync clock.
    #[must_use]
    pub const fn clock(&self) -> &VideoClock {
        &self.clock
    }

    /// Returns a mutable reference to the A/V sync clock.
    pub fn clock_mut(&mut self) -> &mut VideoClock {
        &mut self.clock
    }

    /// Opens a media source and refreshes the reactive snapshot.
    pub fn open(&mut self, source: &VideoSource) -> Result<(), VideoError> {
        self.mailbox.clear();
        let res = self.backend.open(source);
        self.clock.reset(0);
        self.clock.set_paused(true);
        self.refresh_snapshot();
        res
    }

    /// Starts or resumes playback.
    pub fn play(&mut self) -> Result<(), VideoError> {
        let res = self.backend.play();
        if res.is_ok() {
            self.clock.set_paused(false);
        }
        self.refresh_snapshot();
        res
    }

    /// Pauses playback.
    pub fn pause(&mut self) -> Result<(), VideoError> {
        let res = self.backend.pause();
        if res.is_ok() {
            self.clock.set_paused(true);
        }
        self.refresh_snapshot();
        res
    }

    /// Toggles between playing and paused states.
    pub fn toggle_play_pause(&mut self) -> Result<(), VideoError> {
        if self.last_snapshot.state == PlaybackState::Playing {
            self.pause()
        } else {
            self.play()
        }
    }

    /// Seeks playback to `position_ms` and clears stale queued frames.
    pub fn seek_ms(&mut self, position_ms: u64) -> Result<(), VideoError> {
        let res = self.backend.seek_ms(position_ms);
        if res.is_ok() {
            self.mailbox.clear();
            self.clock.reset(position_ms);
        }
        self.refresh_snapshot();
        res
    }

    /// Sets linear playback volume (`0.0..=1.0`).
    pub fn set_volume(&mut self, volume: f32) {
        self.backend.set_volume(volume);
        self.refresh_snapshot();
    }

    /// Sets mute state.
    pub fn set_muted(&mut self, muted: bool) {
        self.backend.set_muted(muted);
        self.refresh_snapshot();
    }

    /// Sets whether playback loops at end-of-stream.
    pub fn set_looping(&mut self, looping: bool) {
        self.backend.set_looping(looping);
        self.refresh_snapshot();
    }

    /// Publishes an externally decoded frame into the non-blocking mailbox.
    pub fn publish_frame(&self, frame: PendingVideoFrame) -> bool {
        self.mailbox.publish(frame)
    }

    /// Non-blocking UI-thread frame pump.
    ///
    /// 1. Polls the backend once (if it produces frames on demand) and publishes into the mailbox.
    /// 2. Takes the latest coalesced frame from the mailbox without blocking.
    /// 3. Optionally evaluates [`VideoClock`] (dropping late frames or holding early frames).
    /// 4. Submits the frame to [`astra_render::submit_video_frame`] and updates reactive state.
    ///
    /// Returns `true` if a valid frame was submitted to `astra-render`.
    pub fn tick(&mut self) -> bool {
        if !self.mailbox.has_pending() {
            if let Some(frame) = self.backend.poll_frame(self.surface_id) {
                self.mailbox.publish(frame);
            }
        }
        let submitted = self.consume_and_submit();
        self.refresh_snapshot();
        submitted
    }

    fn consume_and_submit(&mut self) -> bool {
        let Some(mut frame) = self.mailbox.try_take() else {
            return false;
        };
        if self.sync_to_clock {
            match self.clock.evaluate(frame.pts_ms) {
                ClockDecision::Present => {}
                ClockDecision::Drop { .. } => return false,
                ClockDecision::Repeat { .. } => {
                    self.mailbox.publish(frame);
                    return false;
                }
            }
        }
        frame.surface_id = self.surface_id;
        submit_video_frame(frame)
    }

    fn refresh_snapshot(&mut self) {
        let next = self.backend.snapshot();
        if next != self.last_snapshot {
            self.last_snapshot = next.clone();
            if let Some(sig) = &self.snapshot_signal {
                sig.set(next);
            }
        }
    }
}

/// High-level video player pairing a [`VideoController`] with presentation properties
/// (`fit`, `opacity`, `corner_radius`) to emit [`DrawCommand::VideoSurface`].
pub struct VideoPlayer {
    controller: VideoController,
    fit: VideoFit,
    opacity: f32,
    corner_radius: f32,
}

impl VideoPlayer {
    /// Creates a new player wrapping `controller` with [`VideoFit::Contain`] and full opacity.
    #[must_use]
    pub fn new(controller: VideoController) -> Self {
        Self {
            controller,
            fit: VideoFit::Contain,
            opacity: 1.0,
            corner_radius: 0.0,
        }
    }

    /// Sets the aspect-ratio fit mode (`Contain`, `Cover`, `Fill`).
    pub fn set_fit(&mut self, fit: VideoFit) {
        self.fit = fit;
    }

    /// Returns the configured [`VideoFit`] mode.
    #[must_use]
    pub const fn fit(&self) -> VideoFit {
        self.fit
    }

    /// Sets surface opacity (`0.0..=1.0`).
    pub fn set_opacity(&mut self, opacity: f32) {
        if opacity.is_finite() {
            self.opacity = opacity.clamp(0.0, 1.0);
        }
    }

    /// Sets rounded-corner clip radius in logical pixels.
    pub fn set_corner_radius(&mut self, radius: f32) {
        if radius.is_finite() {
            self.corner_radius = radius.max(0.0);
        }
    }

    /// Returns the underlying [`VideoController`].
    #[must_use]
    pub const fn controller(&self) -> &VideoController {
        &self.controller
    }

    /// Returns a mutable reference to the underlying [`VideoController`].
    pub fn controller_mut(&mut self) -> &mut VideoController {
        &mut self.controller
    }

    /// Returns the `astra-render` surface ID for this player.
    #[must_use]
    pub const fn surface_id(&self) -> u64 {
        self.controller.surface_id()
    }

    /// Opens a media source.
    pub fn open(&mut self, source: &VideoSource) -> Result<(), VideoError> {
        self.controller.open(source)
    }

    /// Starts or resumes playback.
    pub fn play(&mut self) -> Result<(), VideoError> {
        self.controller.play()
    }

    /// Pauses playback.
    pub fn pause(&mut self) -> Result<(), VideoError> {
        self.controller.pause()
    }

    /// Seeks to `position_ms`.
    pub fn seek_ms(&mut self, position_ms: u64) -> Result<(), VideoError> {
        self.controller.seek_ms(position_ms)
    }

    /// Pumps the next frame non-blockingly into `astra-render`.
    pub fn tick(&mut self) -> bool {
        self.controller.tick()
    }

    /// Returns the latest playback snapshot.
    #[must_use]
    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.controller.snapshot()
    }

    /// Builds a [`DrawCommand::VideoSurface`] for rendering this player inside `rect`.
    #[must_use]
    pub fn draw_command(&self, rect: Rect) -> DrawCommand {
        DrawCommand::VideoSurface {
            rect,
            radius: self.corner_radius,
            surface_id: self.controller.surface_id(),
            fit: self.fit,
            opacity: self.opacity,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{MockVideoBackend, MockVideoConfig};
    use astra_render::{take_pending_video_frames, VideoPixelFormat};
    use std::time::{Duration, Instant};

    #[test]
    fn controller_reactive_state_and_non_blocking_submission() {
        let _ = take_pending_video_frames();
        let rt = ReactiveRuntime::new();
        let backend = MockVideoBackend::new(MockVideoConfig {
            width: 32,
            height: 18,
            fps: 30,
            duration_ms: 100,
            format: VideoPixelFormat::Nv12,
        });
        let mut controller = VideoController::with_runtime(&rt, backend);
        let sig = controller.snapshot_signal().expect("reactive signal");

        assert_eq!(sig.get().state, PlaybackState::Idle);
        controller
            .open(&VideoSource::Procedural)
            .expect("open procedural");
        assert_eq!(sig.get().state, PlaybackState::Paused);
        assert_eq!(sig.get().width, 32);

        controller.play().expect("play");
        assert_eq!(sig.get().state, PlaybackState::Playing);
        assert!(controller.tick());

        let submitted = take_pending_video_frames();
        let frame = submitted
            .into_iter()
            .find(|f| f.surface_id == controller.surface_id())
            .expect("submitted video frame");
        assert_eq!(frame.format, VideoPixelFormat::Nv12);
        assert_eq!((frame.width, frame.height), (32, 18));
    }

    #[test]
    fn player_emits_video_surface_draw_command_and_clock_sync() {
        let _ = take_pending_video_frames();
        let backend = MockVideoBackend::new(MockVideoConfig {
            width: 16,
            height: 16,
            fps: 20,
            duration_ms: 500,
            format: VideoPixelFormat::Rgba8,
        });
        let mut controller = VideoController::new(backend);
        controller.set_clock_sync(true);
        controller.clock_mut().set_audio_pts_ms(0);

        let mut player = VideoPlayer::new(controller);
        player.set_fit(VideoFit::Cover);
        player.set_opacity(0.9);
        player.set_corner_radius(8.0);
        player.open(&VideoSource::Procedural).expect("open");
        player.play().expect("play");
        assert!(player.tick());

        // Next frame is at 50ms while clock is still at 0ms -> Repeat (held in mailbox).
        assert!(!player.tick());
        player.controller_mut().clock_mut().set_audio_pts_ms(50);
        assert!(player.tick());

        let cmd = player.draw_command(Rect::new(0.0, 0.0, 320.0, 180.0));
        assert_eq!(
            cmd,
            DrawCommand::VideoSurface {
                rect: Rect::new(0.0, 0.0, 320.0, 180.0),
                radius: 8.0,
                surface_id: player.surface_id(),
                fit: VideoFit::Cover,
                opacity: 0.9,
            }
        );
    }

    #[test]
    fn background_worker_publishes_into_mailbox_without_blocking_ui() {
        let _ = take_pending_video_frames();
        let surface_id = allocate_video_surface_id();
        let mailbox = VideoFrameMailbox::new();
        let backend = MockVideoBackend::with_background_worker(
            MockVideoConfig {
                width: 16,
                height: 16,
                fps: 120,
                duration_ms: 10_000,
                format: VideoPixelFormat::Nv12,
            },
            surface_id,
            mailbox.clone(),
        );
        let mut controller =
            VideoController::with_surface_and_mailbox(surface_id, backend, mailbox, None);
        controller.open(&VideoSource::Procedural).expect("open");
        controller.play().expect("play");

        let deadline = Instant::now() + Duration::from_secs(2);
        let mut submitted = false;
        while Instant::now() < deadline {
            if controller.tick() {
                submitted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(submitted, "expected worker to publish a frame");
        controller.pause().expect("pause");
    }
}
