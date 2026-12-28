//! Backend-agnostic video playback contracts, A/V sync clock, non-blocking frame mailbox,
//! and reactive player controller for Astra UI.
//!
//! # Example
//!
//! ```rust
//! use astra_render::{Rect, VideoFit};
//! use astra_video::{MockVideoBackend, MockVideoConfig, VideoController, VideoPlayer, VideoSource};
//!
//! let backend = MockVideoBackend::new(MockVideoConfig::default());
//! let mut player = VideoPlayer::new(VideoController::new(backend));
//! player.set_fit(VideoFit::Contain);
//! player.open(&VideoSource::Procedural).expect("open");
//! player.play().expect("play");
//! assert!(player.tick());
//! let _cmd = player.draw_command(Rect::new(0.0, 0.0, 640.0, 360.0));
//! ```

pub mod backend;
pub mod clock;
pub mod mailbox;
pub mod player;
pub mod types;

pub use backend::{
    generate_mock_frame, generate_nv12_frame, generate_rgba8_frame, MockVideoBackend,
    MockVideoConfig, VideoBackend,
};
pub use clock::{ClockDecision, VideoClock};
pub use mailbox::{MailboxStats, VideoFrameMailbox};
pub use player::{VideoController, VideoPlayer};
pub use types::{PlaybackSnapshot, PlaybackState, VideoCapabilities, VideoError, VideoSource};
