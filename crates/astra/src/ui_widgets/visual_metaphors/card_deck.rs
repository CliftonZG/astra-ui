//! Swipeable spatial card deck / cover-flow carousel widget.

use crate::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::View;

/// One card item inside [`CardDeckState`].
#[derive(Debug, Clone)]
pub struct DeckCard {
    pub title: String,
    pub subtitle: String,
    pub accent: Color,
}

/// Stateful cover-flow / card-deck stack tracking the front card index.
#[derive(Debug, Clone, Default)]
pub struct CardDeckState {
    pub cards: Vec<DeckCard>,
    pub active: usize,
}

impl CardDeckState {
    pub fn next(&mut self) {
        if !self.cards.is_empty() {
            self.active = (self.active + 1) % self.cards.len();
        }
    }

    pub fn prev(&mut self) {
        if !self.cards.is_empty() {
            self.active = (self.active + self.cards.len() - 1) % self.cards.len();
        }
    }
}

/// Paints a depth-layered cover-flow / card stack (neighboring cards recessed left & right).
pub fn paint_card_deck(ctx: &mut DrawCtx<'_>, state: &CardDeckState, theme: &ThemeTokens) {
    let rect = ctx.rect;
    ctx.clear(theme.surface, 10.0);
    let n = state.cards.len();
    if n == 0 {
        return;
    }
    let card_w = (rect.width * 0.52).clamp(110.0, 260.0);
    let card_h = (rect.height * 0.74).clamp(72.0, 180.0);
    let cx = rect.width * 0.5;
    let cy = rect.height * 0.5;

    // Paint back-to-front: left neighbor, right neighbor, then front card.
    let offsets: &[isize] = if n >= 3 { &[-1, 1, 0] } else if n == 2 { &[1, 0] } else { &[0] };
    for &off in offsets {
        let idx = (state.active as isize + off).rem_euclid(n as isize) as usize;
        let card = &state.cards[idx];
        let scale = if off == 0 { 1.0 } else { 0.84 };
        let w = card_w * scale;
        let h = card_h * scale;
        let x = cx - w * 0.5 + (off as f32) * (card_w * 0.44);
        let y = cy - h * 0.5 + if off == 0 { 0.0 } else { 6.0 };
        let alpha = if off == 0 { 0.96 } else { 0.52 };
        let bg = Color::rgba(card.accent.r * 0.35 + 0.08, card.accent.g * 0.35 + 0.09, card.accent.b * 0.35 + 0.12, alpha);
        ctx.rounded_rect(x, y, w, h, 12.0, bg);
        ctx.rounded_rect(x, y, w, 5.0, 3.0, Color::rgba(card.accent.r, card.accent.g, card.accent.b, alpha));
        ctx.text(x + 12.0, y + 18.0, w - 24.0, 20.0, &card.title, if off == 0 { 14.0 } else { 11.5 }, Color::rgba(0.95, 0.96, 0.98, alpha));
        ctx.text(x + 12.0, y + 44.0, w - 24.0, 18.0, &card.subtitle, 10.5, Color::rgba(0.80, 0.83, 0.88, alpha));
    }
}

/// Interactive cover-flow card deck: click left/right side or drag horizontally to cycle cards.
pub fn card_deck_view(
    id: impl Into<String>,
    width: f32,
    height: f32,
    state: CardDeckState,
    theme: ThemeTokens,
    mut on_step: impl FnMut(i32) + 'static,
) -> impl View {
    interactive_canvas_view(
        id,
        width.max(200.0),
        height.max(110.0),
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_card_deck(&mut ctx, &state, &theme);
        },
        move |ev| match ev {
            CanvasPointerEvent::Down { x, rect, .. } => {
                if x < rect.width * 0.35 {
                    on_step(-1);
                } else if x > rect.width * 0.65 {
                    on_step(1);
                }
            }
            CanvasPointerEvent::Wheel { dy, .. } => {
                on_step(if dy > 0.0 { 1 } else { -1 });
            }
            _ => {}
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::visual_metaphors::{
        paint_before_after_curtain, paint_curve_editor, paint_heatmap_grid, paint_radar_chart,
        paint_subway_stepper, CurtainSpec, CurveNode, HeatmapGrid, RadarAxis, StopStatus,
        SubwayStop,
    };
    use astra_render::{DisplayList, Rect};

    #[test]
    fn all_five_editorial_spatial_metaphors_emit_geometry() {
        let theme = ThemeTokens::dark();
        let rect = Rect::new(0.0, 0.0, 300.0, 160.0);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_before_after_curtain(&mut ctx, &CurtainSpec::default());
        }
        assert!(dl.commands.len() >= 6);

        let mut dl2 = DisplayList::new();
        let stops = vec![
            SubwayStop { label: "Build".into(), status: StopStatus::Completed, lane: 0 },
            SubwayStop { label: "Test".into(), status: StopStatus::Active, lane: 0 },
            SubwayStop { label: "Canary".into(), status: StopStatus::Pending, lane: 1 },
        ];
        {
            let mut ctx = DrawCtx::new(rect, &mut dl2, None);
            paint_subway_stepper(&mut ctx, &stops, &theme);
        }
        assert!(dl2.commands.len() >= 8);

        let mut dl3 = DisplayList::new();
        let grid = HeatmapGrid {
            rows: 5,
            cols: 10,
            cells: (0..50).map(|i| (i % 5) as f32 * 0.25).collect(),
            accent: theme.success(),
        };
        {
            let mut ctx = DrawCtx::new(rect, &mut dl3, None);
            paint_heatmap_grid(&mut ctx, &grid, &theme);
        }
        assert!(dl3.commands.len() >= 50);

        let mut dl4 = DisplayList::new();
        let axes = vec![
            RadarAxis { label: "Speed".into(), value: 0.9 },
            RadarAxis { label: "Safety".into(), value: 0.95 },
            RadarAxis { label: "DX".into(), value: 0.85 },
            RadarAxis { label: "Size".into(), value: 0.75 },
        ];
        {
            let mut ctx = DrawCtx::new(rect, &mut dl4, None);
            paint_radar_chart(&mut ctx, &axes, theme.accent, &theme);
        }
        assert!(dl4.commands.len() >= 10);

        let mut dl5 = DisplayList::new();
        let nodes = vec![
            CurveNode { x: 0.0, y: 0.5 },
            CurveNode { x: 0.4, y: 0.8 },
            CurveNode { x: 1.0, y: 0.4 },
        ];
        {
            let mut ctx = DrawCtx::new(rect, &mut dl5, None);
            paint_curve_editor(&mut ctx, &nodes, Some(1), theme.accent, &theme);
        }
        assert!(dl5.commands.len() >= 10);

        let mut deck = CardDeckState {
            cards: vec![
                DeckCard { title: "One".into(), subtitle: "First".into(), accent: theme.accent },
                DeckCard { title: "Two".into(), subtitle: "Second".into(), accent: theme.success() },
                DeckCard { title: "Three".into(), subtitle: "Third".into(), accent: theme.warning() },
            ],
            active: 0,
        };
        deck.next();
        assert_eq!(deck.active, 1);
        let mut dl6 = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl6, None);
            paint_card_deck(&mut ctx, &deck, &theme);
        }
        assert!(dl6.commands.len() >= 8);
    }
}
