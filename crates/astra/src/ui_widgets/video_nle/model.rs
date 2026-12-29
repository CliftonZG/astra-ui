//! Core Video Editor / NLE data model: frame-accurate SMPTE timecodes,
//! multi-track clips (video filmstrips, audio waveforms, titles), transitions,
//! and 3-way DaVinci-style color grading parameters.

use astra_style_layout::Color;
use std::fmt;

/// Frame-accurate SMPTE timecode (`HH:MM:SS:FF`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timecode {
    pub frames: i64,
    pub fps: f32,
}

impl Timecode {
    #[must_use]
    pub const fn new(frames: i64, fps: f32) -> Self {
        Self { frames, fps }
    }

    /// Formats as `HH:MM:SS:FF` (clamped at zero).
    #[must_use]
    pub fn format_smpte(self) -> String {
        let rate = self.fps.round().max(1.0) as i64;
        let f = self.frames.max(0);
        let ff = f % rate;
        let total_secs = f / rate;
        let ss = total_secs % 60;
        let mm = (total_secs / 60) % 60;
        let hh = total_secs / 3600;
        format!("{hh:02}:{mm:02}:{ss:02}:{ff:02}")
    }
}

impl fmt::Display for Timecode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.format_smpte())
    }
}

/// Type of track in an NLE sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Title,
    Adjustment,
}

/// Built-in clip transition styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionKind {
    #[default]
    None,
    CrossDissolve,
    DipToBlack,
    Wipe,
}

/// Single media clip placed on an [`NleTrack`].
#[derive(Debug, Clone, PartialEq)]
pub struct NleClip {
    pub id: u64,
    pub title: String,
    pub start_frame: i64,
    pub duration_frames: i64,
    pub source_in_frame: i64,
    pub color: Color,
    pub opacity: f32,
    pub gain_db: f32,
    pub speed: f32,
    pub transition_in: TransitionKind,
    pub waveform_peaks: Vec<f32>,
}

impl NleClip {
    #[must_use]
    pub fn new(
        id: u64,
        title: impl Into<String>,
        start_frame: i64,
        duration_frames: i64,
        color: impl Into<Color>,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            start_frame,
            duration_frames: duration_frames.max(1),
            source_in_frame: 0,
            color: color.into(),
            opacity: 1.0,
            gain_db: 0.0,
            speed: 1.0,
            transition_in: TransitionKind::None,
            waveform_peaks: Vec::new(),
        }
    }

    #[must_use]
    pub const fn end_frame(&self) -> i64 {
        self.start_frame + self.duration_frames
    }
}

/// One horizontal track in the multi-track NLE timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct NleTrack {
    pub id: u64,
    pub name: String,
    pub kind: TrackKind,
    pub muted: bool,
    pub solo: bool,
    pub locked: bool,
    pub height_px: f32,
    pub clips: Vec<NleClip>,
}

impl NleTrack {
    #[must_use]
    pub fn new(id: u64, name: impl Into<String>, kind: TrackKind) -> Self {
        let height_px = match kind {
            TrackKind::Video => 54.0,
            TrackKind::Audio => 46.0,
            TrackKind::Title | TrackKind::Adjustment => 36.0,
        };
        Self {
            id,
            name: name.into(),
            kind,
            muted: false,
            solo: false,
            locked: false,
            height_px,
            clips: Vec::new(),
        }
    }
}

/// DaVinci Resolve-style 3-way color grading state (Lift / Gamma / Gain + primaries).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorGrade {
    /// Shadow wheel offset `[-0.5..=0.5]` per `(r, g, b)`.
    pub lift: [f32; 3],
    /// Midtone wheel offset `[-0.5..=0.5]` per `(r, g, b)`.
    pub gamma: [f32; 3],
    /// Highlight multiplier `[0.5..=1.5]` per `(r, g, b)`.
    pub gain: [f32; 3],
    pub contrast: f32,
    pub saturation: f32,
}

impl Default for ColorGrade {
    fn default() -> Self {
        Self {
            lift: [0.0, 0.0, 0.0],
            gamma: [0.0, 0.0, 0.0],
            gain: [1.0, 1.0, 1.0],
            contrast: 1.0,
            saturation: 1.0,
        }
    }
}

impl ColorGrade {
    /// Applies Lift / Gamma / Gain + Contrast + Saturation to a normalized RGB triple.
    #[must_use]
    pub fn apply_rgb(self, rgb: [f32; 3]) -> [f32; 3] {
        let mut out = [0.0_f32; 3];
        for i in 0..3 {
            let mut v = rgb[i] * self.gain[i] + self.lift[i] + self.gamma[i] * 0.5;
            v = (v - 0.5) * self.contrast + 0.5;
            out[i] = v.clamp(0.0, 1.0);
        }
        let luma = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
        for c in &mut out {
            *c = (luma + (*c - luma) * self.saturation).clamp(0.0, 1.0);
        }
        out
    }
}

/// Complete NLE sequence state: tracks, playhead, In/Out range, zoom, and color grade.
#[derive(Debug, Clone)]
pub struct NleTimeline {
    pub title: String,
    pub fps: f32,
    pub playhead_frame: i64,
    pub in_marker: Option<i64>,
    pub out_marker: Option<i64>,
    pub zoom_px_per_frame: f32,
    pub scroll_frame: i64,
    pub magnetic_snap: bool,
    pub playing: bool,
    pub selected_clip: Option<u64>,
    pub grade: ColorGrade,
    pub tracks: Vec<NleTrack>,
    pub(crate) next_clip_id: u64,
}

impl NleTimeline {
    #[must_use]
    pub fn new(title: impl Into<String>, fps: f32) -> Self {
        Self {
            title: title.into(),
            fps: fps.max(1.0),
            playhead_frame: 0,
            in_marker: None,
            out_marker: None,
            zoom_px_per_frame: 2.2,
            scroll_frame: 0,
            magnetic_snap: true,
            playing: false,
            selected_clip: None,
            grade: ColorGrade::default(),
            tracks: Vec::new(),
            next_clip_id: 100,
        }
    }

    #[must_use]
    pub const fn playhead_timecode(&self) -> Timecode {
        Timecode::new(self.playhead_frame, self.fps)
    }

    #[must_use]
    pub fn selected_clip_ref(&self) -> Option<&NleClip> {
        let id = self.selected_clip?;
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .find(|c| c.id == id)
    }
}
