//! Gemini Live / ChatGPT Advanced Voice / Grok Voice HUD & audio-reactive orb.
//!
//! Renders an animated concentric audio-reactive orb onto [`DrawCtx`] driven by
//! live microphone/TTS amplitude levels and [`VoicePhase`], plus a caption strip,
//! camera/screen-share status pills, barge-in interrupt, mute, and end-call bar.

use crate::ui::{button, container, hstack, text, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Active state of a realtime voice / multimodal live session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoicePhase {
    #[default]
    Listening,
    Thinking,
    Speaking,
    Interrupted,
    Muted,
}

/// GUI state for a Gemini Live / ChatGPT Voice / Grok Voice session.
#[derive(Debug, Clone)]
pub struct VoiceLiveState {
    pub phase: VoicePhase,
    /// Normalized microphone amplitude in `0.0..=1.0`.
    pub input_level: f32,
    /// Normalized assistant TTS amplitude in `0.0..=1.0`.
    pub output_level: f32,
    /// Animation phase time in seconds.
    pub elapsed_secs: f32,
    pub live_caption: String,
    pub camera_sharing: bool,
    pub screen_sharing: bool,
    pub voice_name: String,
}

impl Default for VoiceLiveState {
    fn default() -> Self {
        Self {
            phase: VoicePhase::Listening,
            input_level: 0.15,
            output_level: 0.0,
            elapsed_secs: 0.0,
            live_caption: String::new(),
            camera_sharing: false,
            screen_sharing: false,
            voice_name: "Nova".into(),
        }
    }
}

impl VoiceLiveState {
    pub fn tick(&mut self, dt_secs: f32, input_level: f32, output_level: f32) {
        self.elapsed_secs += dt_secs.max(0.0);
        self.input_level = input_level.clamp(0.0, 1.0);
        self.output_level = output_level.clamp(0.0, 1.0);
    }

    pub fn toggle_mute(&mut self) {
        self.phase = if self.phase == VoicePhase::Muted {
            VoicePhase::Listening
        } else {
            VoicePhase::Muted
        };
    }

    /// Triggers user barge-in interruption while the assistant is speaking.
    pub fn interrupt(&mut self) {
        if self.phase == VoicePhase::Speaking || self.phase == VoicePhase::Thinking {
            self.phase = VoicePhase::Interrupted;
            self.output_level = 0.0;
        }
    }
}

/// Paints an audio-reactive Gemini Live / ChatGPT Voice concentric orb onto [`DrawCtx`].
pub fn paint_voice_orb(ctx: &mut DrawCtx<'_>, state: &VoiceLiveState, theme: &ThemeTokens) {
    ctx.clear(theme.background, 16.0);
    let cx = ctx.rect.width * 0.5;
    let cy = ctx.rect.height * 0.5;
    let base_r = (ctx.rect.width.min(ctx.rect.height) * 0.22).clamp(28.0, 96.0);

    let (primary, energy) = match state.phase {
        VoicePhase::Listening => (Color::rgba(0.26, 0.58, 0.98, 1.0), state.input_level),
        VoicePhase::Thinking => (Color::rgba(0.68, 0.44, 0.98, 1.0), 0.45),
        VoicePhase::Speaking => (Color::rgba(0.22, 0.80, 0.72, 1.0), state.output_level),
        VoicePhase::Interrupted => (Color::rgba(0.95, 0.62, 0.22, 1.0), 0.35),
        VoicePhase::Muted => (Color::rgba(0.45, 0.48, 0.54, 1.0), 0.0),
    };

    let pulse = (state.elapsed_secs * 3.2).sin() * 0.08 * (0.3 + energy);
    let r_outer = base_r * (1.42 + energy * 0.45 + pulse);
    let r_mid = base_r * (1.16 + energy * 0.28 - pulse * 0.5);
    let r_core = base_r * (0.92 + energy * 0.14);

    ctx.circle(cx, cy, r_outer, Color::rgba(primary.r, primary.g, primary.b, 0.14));
    ctx.circle(cx, cy, r_mid, Color::rgba(primary.r, primary.g, primary.b, 0.32));
    ctx.circle(cx, cy, r_core, Color::rgba(primary.r, primary.g, primary.b, 0.92));

    // Equalizer bars inside the core during Listening/Speaking
    let bar_count = 5usize;
    let spacing = 8.0;
    let start_x = cx - ((bar_count - 1) as f32 * spacing) * 0.5;
    for i in 0..bar_count {
        let wave = ((state.elapsed_secs * 6.0) + (i as f32) * 0.9).sin().abs();
        let h = 6.0 + (22.0 * energy * (0.4 + 0.6 * wave));
        let x = start_x + (i as f32) * spacing;
        ctx.line(
            x,
            cy - h * 0.5,
            x,
            cy + h * 0.5,
            3.0,
            Color::rgba(1.0, 1.0, 1.0, 0.92),
        );
    }
}

/// Renders the Voice Live HUD controls, camera/screen pills, and live caption strip.
#[must_use]
pub fn voice_live_hud_view(state: &VoiceLiveState, theme: &ThemeTokens) -> ViewNode {
    let phase_label = match state.phase {
        VoicePhase::Listening => "Listening...",
        VoicePhase::Thinking => "Thinking...",
        VoicePhase::Speaking => "Speaking",
        VoicePhase::Interrupted => "Interrupted",
        VoicePhase::Muted => "Mic Muted",
    };

    let mut status_row = hstack(8.0)
        .push(text(format!("Live • {} • {phase_label}", state.voice_name)).font_size(13.0));
    if state.camera_sharing {
        status_row = status_row.push(
            container(text("Camera On").font_size(11.0))
                .pad(4.0)
                .rounded(6.0)
                .background(theme.background),
        );
    }
    if state.screen_sharing {
        status_row = status_row.push(
            container(text("Screen Shared").font_size(11.0))
                .pad(4.0)
                .rounded(6.0)
                .background(theme.background),
        );
    }

    let controls = hstack(10.0)
        .push(button(if state.phase == VoicePhase::Muted { "Unmute" } else { "Mute" }).style(ButtonStyle::Secondary))
        .push(button("Camera").style(ButtonStyle::Ghost))
        .push(button("Share Screen").style(ButtonStyle::Ghost))
        .push(button("Interrupt").style(ButtonStyle::Secondary))
        .push(button("End Live").style(ButtonStyle::Destructive));

    let caption = if state.live_caption.is_empty() {
        "Speak naturally or share your screen..."
    } else {
        state.live_caption.as_str()
    };

    let mut next_id = 1u64;
    container(
        vstack(10.0)
            .push(status_row)
            .push(text(caption).font_size(14.0))
            .push(controls),
    )
    .pad(14.0)
    .rounded(14.0)
    .background(theme.surface)
    .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn voice_live_orb_paints_and_handles_mute_and_interrupt() {
        let mut st = VoiceLiveState {
            phase: VoicePhase::Speaking,
            live_caption: "Sure, let's review your Rust architecture.".into(),
            ..Default::default()
        };
        st.tick(0.016, 0.05, 0.82);

        let theme = ThemeTokens::dark();
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 260.0, 260.0), &mut dl, None);
            paint_voice_orb(&mut ctx, &st, &theme);
        }
        assert!(!dl.is_empty());

        st.interrupt();
        assert_eq!(st.phase, VoicePhase::Interrupted);
        st.toggle_mute();
        assert_eq!(st.phase, VoicePhase::Muted);

        let _hud = voice_live_hud_view(&st, &theme);
    }
}
