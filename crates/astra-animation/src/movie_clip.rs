//! Flash-inspired timeline state machine ([`MovieClip`]) with frame labels,
//! frame actions, and keyframed scalar property tracks.
//!
//! Unlike pure physics springs or one-shot tweens, a `MovieClip` owns an
//! independent playhead that can loop, jump between named frame labels
//! (`goto_and_play` / `goto_and_stop`), fire cue events at exact frames, and
//! sample synchronized property tracks for interactive diagrams, cutscenes, and
//! multi-stage UI choreography.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Action executed when a [`MovieClip`] playhead crosses a frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameAction {
    /// Pause the playhead on this frame.
    Stop,
    /// Jump to a named frame label and continue playing.
    GotoAndPlay(String),
    /// Jump to a named frame label and pause.
    GotoAndStop(String),
    /// Emit a named cue event returned by [`MovieClip::advance`].
    Emit(String),
}

/// Interpolation curve applied between a keyframe and the next keyframe on a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrackEasing {
    /// Constant-rate linear interpolation.
    #[default]
    Linear,
    /// Quadratic ease-in (`t^2`).
    EaseIn,
    /// Quadratic ease-out (`1 - (1 - t)^2`).
    EaseOut,
    /// Smoothstep cubic ease-in-out (`3t^2 - 2t^3`).
    EaseInOut,
    /// Hold the keyframe value until the next keyframe (classic frame-by-frame).
    Step,
}

impl TrackEasing {
    #[inline]
    #[must_use]
    pub fn eval(self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::EaseIn => u * u,
            Self::EaseOut => {
                let inv = 1.0 - u;
                1.0 - inv * inv
            }
            Self::EaseInOut => u * u * (3.0 - 2.0 * u),
            Self::Step => {
                if u >= 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// A single keyframe on a named scalar property track.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrackKeyframe {
    pub frame: u32,
    pub value: f32,
    pub easing: TrackEasing,
}

/// Independent timeline playhead with labels, frame actions, and property tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MovieClip {
    fps: f32,
    total_frames: u32,
    current_frame: f32,
    playing: bool,
    looping: bool,
    labels: BTreeMap<String, u32>,
    frame_actions: BTreeMap<u32, Vec<FrameAction>>,
    tracks: BTreeMap<String, Vec<TrackKeyframe>>,
}

impl MovieClip {
    /// Creates a new playing, looping timeline with `fps` frames per second and `total_frames`.
    #[must_use]
    pub fn new(fps: f32, total_frames: u32) -> Self {
        Self {
            fps: if fps.is_finite() && fps > 0.0 {
                fps
            } else {
                24.0
            },
            total_frames: total_frames.max(1),
            current_frame: 0.0,
            playing: true,
            looping: true,
            labels: BTreeMap::new(),
            frame_actions: BTreeMap::new(),
            tracks: BTreeMap::new(),
        }
    }

    /// Configures whether the playhead wraps back to frame `0` after the last frame.
    #[must_use]
    pub fn with_looping(mut self, looping: bool) -> Self {
        self.looping = looping;
        self
    }

    /// Registers a named frame label (clamped to `0..total_frames`).
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>, frame: u32) -> Self {
        let clamped = frame.min(self.total_frames.saturating_sub(1));
        self.labels.insert(label.into(), clamped);
        self
    }

    /// Attaches a [`FrameAction`] to `frame` (clamped to `0..total_frames`).
    #[must_use]
    pub fn with_action(mut self, frame: u32, action: FrameAction) -> Self {
        let clamped = frame.min(self.total_frames.saturating_sub(1));
        self.frame_actions.entry(clamped).or_default().push(action);
        self
    }

    /// Adds a linearly interpolated keyframe to `track`.
    #[must_use]
    pub fn with_keyframe(self, track: impl Into<String>, frame: u32, value: f32) -> Self {
        self.with_eased_keyframe(track, frame, value, TrackEasing::Linear)
    }

    /// Adds a keyframe with explicit [`TrackEasing`] to `track`.
    #[must_use]
    pub fn with_eased_keyframe(
        mut self,
        track: impl Into<String>,
        frame: u32,
        value: f32,
        easing: TrackEasing,
    ) -> Self {
        let clamped = frame.min(self.total_frames.saturating_sub(1));
        let keys = self.tracks.entry(track.into()).or_default();
        if let Some(existing) = keys.iter_mut().find(|k| k.frame == clamped) {
            existing.value = value;
            existing.easing = easing;
        } else {
            keys.push(TrackKeyframe {
                frame: clamped,
                value,
                easing,
            });
            keys.sort_by_key(|k| k.frame);
        }
        self
    }

    /// Resumes playback from the current playhead position.
    pub fn play(&mut self) {
        self.playing = true;
    }

    /// Pauses playback at the current playhead position.
    pub fn stop(&mut self) {
        self.playing = false;
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    #[must_use]
    pub const fn fps(&self) -> f32 {
        self.fps
    }

    #[must_use]
    pub const fn total_frames(&self) -> u32 {
        self.total_frames
    }

    /// Fractional playhead position in `[0.0, total_frames)`.
    #[must_use]
    pub const fn current_frame(&self) -> f32 {
        self.current_frame
    }

    /// Integer frame index currently active (`0..total_frames`).
    #[must_use]
    pub fn current_frame_index(&self) -> u32 {
        (self.current_frame.floor() as u32).min(self.total_frames.saturating_sub(1))
    }

    /// Normalized playback progress in `[0.0, 1.0]`.
    #[must_use]
    pub fn normalized_progress(&self) -> f32 {
        if self.total_frames <= 1 {
            return 0.0;
        }
        (self.current_frame / (self.total_frames - 1) as f32).clamp(0.0, 1.0)
    }

    /// Resolves a named label to its frame index.
    #[must_use]
    pub fn label_frame(&self, label: &str) -> Option<u32> {
        self.labels.get(label).copied()
    }

    /// Jumps immediately to `frame` without changing play/pause state.
    pub fn goto_frame(&mut self, frame: u32) {
        let clamped = frame.min(self.total_frames.saturating_sub(1));
        self.current_frame = clamped as f32;
    }

    /// Jumps to `label` and starts playing. Returns `false` if `label` does not exist.
    pub fn goto_and_play(&mut self, label: &str) -> bool {
        if let Some(frame) = self.label_frame(label) {
            self.current_frame = frame as f32;
            self.playing = true;
            true
        } else {
            false
        }
    }

    /// Jumps to `label` and pauses. Returns `false` if `label` does not exist.
    pub fn goto_and_stop(&mut self, label: &str) -> bool {
        if let Some(frame) = self.label_frame(label) {
            self.current_frame = frame as f32;
            self.playing = false;
            true
        } else {
            false
        }
    }

    /// Advances the playhead by `dt_secs`, firing every crossed frame action in order.
    ///
    /// Returns all [`FrameAction::Emit`] event names triggered during this step.
    pub fn advance(&mut self, dt_secs: f32) -> Vec<String> {
        let mut emitted = Vec::new();
        if !self.playing || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return emitted;
        }

        let mut remaining = dt_secs * self.fps;
        let last_frame = self.total_frames.saturating_sub(1);
        let mut jumps = 0_u8;
        const MAX_JUMPS_PER_TICK: u8 = 16;

        while remaining > 0.0 && self.playing {
            let cur_idx = self.current_frame_index();
            let next_boundary = (cur_idx + 1) as f32;
            let dist_to_next = (next_boundary - self.current_frame).max(0.0);

            if remaining < dist_to_next {
                self.current_frame += remaining;
                break;
            }

            remaining -= dist_to_next;
            let entered_frame = if cur_idx + 1 >= self.total_frames {
                if self.looping {
                    self.current_frame = 0.0;
                    0
                } else {
                    self.current_frame = last_frame as f32;
                    self.playing = false;
                    break;
                }
            } else {
                let next = cur_idx + 1;
                self.current_frame = next as f32;
                next
            };

            let actions = self
                .frame_actions
                .get(&entered_frame)
                .cloned()
                .unwrap_or_default();

            let mut jumped = false;
            for action in actions {
                match action {
                    FrameAction::Emit(name) => emitted.push(name),
                    FrameAction::Stop => {
                        self.playing = false;
                        break;
                    }
                    FrameAction::GotoAndStop(label) => {
                        if let Some(target) = self.label_frame(&label) {
                            self.current_frame = target as f32;
                        }
                        self.playing = false;
                        jumped = true;
                        break;
                    }
                    FrameAction::GotoAndPlay(label) => {
                        if let Some(target) = self.label_frame(&label) {
                            self.current_frame = target as f32;
                            self.playing = true;
                            jumped = true;
                            jumps = jumps.saturating_add(1);
                            break;
                        }
                    }
                }
            }

            if jumped && jumps >= MAX_JUMPS_PER_TICK {
                break;
            }
        }

        emitted
    }

    /// Samples a named scalar property track at the current fractional playhead position.
    #[must_use]
    pub fn sample(&self, track: &str) -> Option<f32> {
        let keys = self.tracks.get(track)?;
        if keys.is_empty() {
            return None;
        }
        let f = self.current_frame;
        if keys.len() == 1 || f <= keys[0].frame as f32 {
            return Some(keys[0].value);
        }
        let last = keys[keys.len() - 1];
        if f >= last.frame as f32 {
            return Some(last.value);
        }
        for pair in keys.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let af = a.frame as f32;
            let bf = b.frame as f32;
            if f >= af && f <= bf {
                let span = (bf - af).max(f32::EPSILON);
                let u = a.easing.eval((f - af) / span);
                return Some(a.value + (b.value - a.value) * u);
            }
        }
        Some(last.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_clip_fires_actions_and_loops_between_labels() {
        let mut clip = MovieClip::new(24.0, 48)
            .with_label("intro", 0)
            .with_label("loop_start", 12)
            .with_action(6, FrameAction::Emit("spark".into()))
            .with_action(24, FrameAction::Emit("beat".into()))
            .with_action(24, FrameAction::GotoAndPlay("loop_start".into()));

        // Advance 1.0 second = 24 frames: crosses frame 6 ("spark") and frame 24 ("beat" -> jumps to 12)
        let events = clip.advance(1.0);
        assert_eq!(events, vec!["spark".to_string(), "beat".to_string()]);
        assert_eq!(clip.current_frame_index(), 12);
        assert!(clip.is_playing());
    }

    #[test]
    fn movie_clip_stop_action_halts_playhead_on_exact_frame() {
        let mut clip = MovieClip::new(10.0, 20)
            .with_action(5, FrameAction::Emit("paused".into()))
            .with_action(5, FrameAction::Stop);

        let events = clip.advance(2.0); // would be 20 frames without Stop
        assert_eq!(events, vec!["paused".to_string()]);
        assert!(!clip.is_playing());
        assert_eq!(clip.current_frame_index(), 5);
    }

    #[test]
    fn movie_clip_one_shot_clamps_at_end() {
        let mut clip = MovieClip::new(10.0, 10).with_looping(false);
        clip.advance(5.0);
        assert!(!clip.is_playing());
        assert_eq!(clip.current_frame_index(), 9);
        assert!((clip.normalized_progress() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn movie_clip_tracks_sample_linear_eased_and_step() {
        let mut clip = MovieClip::new(10.0, 20)
            .with_keyframe("x", 0, 0.0)
            .with_keyframe("x", 10, 100.0)
            .with_eased_keyframe("alpha", 0, 0.0, TrackEasing::EaseInOut)
            .with_keyframe("alpha", 10, 1.0)
            .with_eased_keyframe("sprite", 0, 1.0, TrackEasing::Step)
            .with_keyframe("sprite", 10, 2.0);

        clip.advance(0.25); // frame 2.5
        assert!((clip.sample("x").unwrap() - 25.0).abs() < 1e-4);
        // Smoothstep(0.25) = 0.0625 * (3 - 0.5) = 0.15625
        assert!((clip.sample("alpha").unwrap() - 0.15625).abs() < 1e-4);
        assert_eq!(clip.sample("sprite"), Some(1.0));

        clip.goto_frame(10);
        assert_eq!(clip.sample("sprite"), Some(2.0));
    }

    #[test]
    fn movie_clip_serde_roundtrip() {
        let clip = MovieClip::new(30.0, 60)
            .with_label("idle", 0)
            .with_action(30, FrameAction::GotoAndStop("idle".into()))
            .with_keyframe("scale", 0, 1.0)
            .with_keyframe("scale", 30, 1.5);
        let json = serde_json::to_string(&clip).unwrap();
        let decoded: MovieClip = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, clip);
    }
}
