//! Live Demo: Editorial, Spatial & Data Metaphors
//! (Before/After Curtain, Subway Stepper, Contribution Heatmap, Radar Chart, Parametric EQ Curve,
//! and Swipeable Card Deck).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_visual_metaphors`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::visual_metaphors::{
    before_after_curtain_view, card_deck_view, curve_editor_view, paint_heatmap_grid,
    paint_radar_chart, subway_stepper_view, CardDeckState, CurtainSpec, CurveNode, DeckCard,
    HeatmapGrid, RadarAxis, StopStatus, SubwayStop,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let split = signal(0.52_f32);
    let active_stop = signal(2usize);
    let deck_idx = signal(0usize);
    let eq_nodes = Rc::new(RefCell::new(vec![
        CurveNode { x: 0.05, y: 0.45 },
        CurveNode { x: 0.28, y: 0.72 },
        CurveNode { x: 0.56, y: 0.38 },
        CurveNode { x: 0.80, y: 0.68 },
        CurveNode { x: 0.96, y: 0.50 },
    ]));
    let selected_eq = signal(Some(1usize));
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Editorial, Spatial & Data Metaphors")
        .size(1060.0, 660.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let step = active_stop.get();

        let stops = vec![
            SubwayStop { label: "Plan".into(), status: if step > 0 { StopStatus::Completed } else { StopStatus::Active }, lane: 0 },
            SubwayStop { label: "Build".into(), status: if step > 1 { StopStatus::Completed } else if step == 1 { StopStatus::Active } else { StopStatus::Pending }, lane: 0 },
            SubwayStop { label: "Canary".into(), status: if step > 2 { StopStatus::Completed } else if step == 2 { StopStatus::Active } else { StopStatus::Pending }, lane: 1 },
            SubwayStop { label: "Audit".into(), status: if step > 3 { StopStatus::Completed } else if step == 3 { StopStatus::Active } else { StopStatus::Pending }, lane: 0 },
            SubwayStop { label: "Ship".into(), status: if step == 4 { StopStatus::Active } else { StopStatus::Pending }, lane: 0 },
        ];

        let curtain = before_after_curtain_view(
            "curtain_live",
            490.0,
            150.0,
            CurtainSpec {
                split: split.get(),
                ..CurtainSpec::default()
            },
            move |v| split.set(v),
        );

        let stepper = subway_stepper_view("subway_live", 490.0, 110.0, stops, theme.clone(), move |idx| {
            active_stop.set(idx);
        });

        let heatmap_canvas = canvas_view("heatmap_live", 240.0, 140.0, move |rect, dl| {
            let t = ThemeTokens::dark();
            let cells: Vec<f32> = (0..84).map(|i| ((i * 37 + 13) % 10) as f32 / 9.0).collect();
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_heatmap_grid(&mut ctx, &HeatmapGrid { rows: 7, cols: 12, cells, accent: t.success() }, &t);
        });

        let radar_canvas = canvas_view("radar_live", 236.0, 140.0, move |rect, dl| {
            let t = ThemeTokens::dark();
            let axes = vec![
                RadarAxis { label: "FPS".into(), value: 0.94 },
                RadarAxis { label: "Layout".into(), value: 0.88 },
                RadarAxis { label: "Audio".into(), value: 0.82 },
                RadarAxis { label: "A11y".into(), value: 0.90 },
                RadarAxis { label: "Size".into(), value: 0.86 },
            ];
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_radar_chart(&mut ctx, &axes, t.accent, &t);
        });

        let eq_ref = Rc::clone(&eq_nodes);
        let eq = curve_editor_view(
            "eq_curve_live",
            (490.0, 150.0),
            eq_nodes.borrow().clone(),
            selected_eq.get(),
            theme.accent,
            theme.clone(),
            move |idx, nx, ny| {
                if let Some(n) = eq_ref.borrow_mut().get_mut(idx) {
                    n.x = nx;
                    n.y = ny;
                }
                selected_eq.set(Some(idx));
                tick.update(|v| *v += 1);
            },
        );

        let deck_state = CardDeckState {
            cards: vec![
                DeckCard { title: "Liquid Glass".into(), subtitle: "Dual Kawase blur".into(), accent: theme.accent },
                DeckCard { title: "Audio Studio".into(), subtitle: "Waveforms & RC-20 dials".into(), accent: theme.warning() },
                DeckCard { title: "Embedded MCU".into(), subtitle: "no_std RGB565 strips".into(), accent: theme.success() },
            ],
            active: deck_idx.get(),
        };
        let deck = card_deck_view("card_deck_live", 490.0, 175.0, deck_state, theme.clone(), move |dir| {
            deck_idx.update(|i| {
                let n = 3isize;
                *i = (*i as isize + dir as isize).rem_euclid(n) as usize;
            });
        });

        let left_col = VStack::new(10.0)
            .push(txt!("Before / After Curtain ({:.0}%)", split.get() * 100.0).font_size(13.0).semibold())
            .push(curtain)
            .push(txt!("Subway Route Stepper (Click stations)").font_size(13.0).semibold())
            .push(stepper)
            .push(txt!("Contribution Heatmap & Radar Chart").font_size(13.0).semibold())
            .push(HStack::new(14.0).push(heatmap_canvas).push(radar_canvas));

        let right_col = VStack::new(10.0)
            .push(txt!("Parametric EQ / Transfer Curve (Drag nodes)").font_size(13.0).semibold())
            .push(eq)
            .push(txt!("Spatial Card Deck (Click left/right or scroll)").font_size(13.0).semibold())
            .push(deck)
            .push(
                HStack::new(8.0)
                    .push(button("Prev Card").style(ButtonStyle::Secondary).on_click(move || {
                        deck_idx.update(|i| *i = (*i + 2) % 3);
                    }))
                    .push(button("Next Card").style(ButtonStyle::Primary).on_click(move || {
                        deck_idx.update(|i| *i = (*i + 1) % 3);
                    })),
            );

        VStack::new(12.0)
            .push(txt!("Editorial, Spatial & Data Metaphors").font_size(19.0).bold())
            .push(HStack::new(20.0).push(left_col).push(right_col))
            .pad(20.0)
            .background(theme.background)
    });
}
