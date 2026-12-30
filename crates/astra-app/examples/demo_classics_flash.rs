//! Live Demo: Flash Primitives + Classic HCI (Pie/Marking Menus, Tangle, Plumber, ShapeTween).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_classics_flash`

use astra::prelude::*;
use astra::ui_widgets::canvas_paint::{interactive_canvas_view, CanvasPointerEvent};
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::{ShapeTween, VectorPath};
use astra_style_layout::{Color, ThemeTokens};
use std::cell::RefCell;
use std::rc::Rc;

fn make_tween() -> ShapeTween {
    let mut square = VectorPath::new();
    square
        .move_to(20.0, 20.0)
        .line_to(110.0, 20.0)
        .line_to(110.0, 110.0)
        .line_to(20.0, 110.0)
        .close();
    let mut diamond = VectorPath::new();
    diamond
        .move_to(65.0, 10.0)
        .line_to(120.0, 65.0)
        .line_to(65.0, 120.0)
        .line_to(10.0, 65.0)
        .close();
    ShapeTween::from_paths(&square, &diamond, 24, true)
}

fn main() {
    let pie = Rc::new(RefCell::new(PieMenuState::new(
        vec![
            PieItem::new("cut", "Cut"),
            PieItem::new("copy", "Copy"),
            PieItem::new("paste", "Paste"),
            PieItem::new("duplicate", "Duplicate"),
            PieItem::new("group", "Group"),
            PieItem::new("delete", "Delete"),
        ],
        PieMenuConfig::default(),
    )));
    let last_pie = signal("Click & drag on the Pie Menu canvas (or quick-flick to Mark)".to_string());
    let tween_t = signal(0.35_f32);
    let angle_deg = signal(45.0_f64);
    let plumber = Plumber::with_standard_rules();
    let plumb_sample = signal("37.7749, -122.4194".to_string());

    let cfg = AppConfig::default()
        .title("Astra UI — Flash Primitives & Classic HCI Demo")
        .size(960.0, 620.0);

    run_app(cfg, move || {
        let theme = ThemeTokens::dark();
        let t_val = tween_t.get();
        let pie_draw = Rc::clone(&pie);
        let pie_input = Rc::clone(&pie);

        let pie_canvas = interactive_canvas_view(
            "classics_pie_canvas",
            440.0,
            280.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                ctx.clear(Color::rgba(0.09, 0.10, 0.14, 1.0), 12.0);
                pie_draw.borrow().render(&mut ctx, &ThemeTokens::dark());
            },
            move |ev| {
                let mut st = pie_input.borrow_mut();
                match ev {
                    CanvasPointerEvent::Down { x, y, .. } => {
                        st.open(x, y);
                        st.tick(0.25);
                    }
                    CanvasPointerEvent::Drag { x, y, .. } => {
                        st.pointer_move(x, y);
                    }
                    CanvasPointerEvent::Up { x, y, .. } => {
                        let out = st.pointer_up(x, y);
                        last_pie.set(format!("Pie outcome: {out:?}"));
                    }
                    _ => {}
                }
            },
        );

        let tween_canvas = canvas_view("flash_tween_canvas", 220.0, 140.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            ctx.clear(Color::rgba(0.09, 0.10, 0.14, 1.0), 10.0);
            let tw = make_tween();
            ctx.shape_tween_fill(&tw, t_val, Color::rgba(0.32, 0.68, 0.98, 0.85));
        });

        let deg = angle_deg.get();
        let rad = deg.to_radians();
        let range_m = (20.0_f64 * 20.0 * (2.0 * rad).sin()) / 9.81;

        let sample = plumb_sample.get();
        let routed = plumber.match_route(&sample);

        let header = Text::new("Flash ShapeTween • Don Hopkins Pie/Marking Menu • Bret Victor Tangle • Plan 9 Plumber")
            .font_size(14.0);

        let controls = HStack::new(8.0)
            .push(
                button("Morph -")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || tween_t.update(|v| *v = (*v - 0.2).clamp(0.0, 1.0))),
            )
            .push(
                button("Morph +")
                    .style(ButtonStyle::Primary)
                    .on_click(move || tween_t.update(|v| *v = (*v + 0.2).clamp(0.0, 1.0))),
            )
            .push(
                button("Angle -5°")
                    .style(ButtonStyle::Ghost)
                    .on_click(move || angle_deg.update(|v| *v = (*v - 5.0).clamp(5.0, 85.0))),
            )
            .push(
                button("Angle +5°")
                    .style(ButtonStyle::Ghost)
                    .on_click(move || angle_deg.update(|v| *v = (*v + 5.0).clamp(5.0, 85.0))),
            )
            .push(
                button("Plumb #FF55AA")
                    .style(ButtonStyle::Secondary)
                    .on_click(move || plumb_sample.set("#FF55AA".to_string())),
            );

        let right_col = VStack::new(12.0)
            .push(Text::new(format!("Flash ShapeTween (t = {t_val:.2})")).font_size(13.0))
            .push(tween_canvas)
            .push(
                container(
                    Text::new(format!(
                        "Tangle Explorable: Launch at {deg:.0}° (v=20m/s) → Range = {range_m:.1} m"
                    ))
                    .font_size(12.5),
                )
                .pad(10.0)
                .rounded(8.0)
                .background(theme.surface),
            )
            .push(
                container(
                    Text::new(format!("Plumber(\"{sample}\") → {routed:?}")).font_size(12.0),
                )
                .pad(10.0)
                .rounded(8.0)
                .background(theme.surface),
            );

        VStack::new(14.0)
            .push(header)
            .push(controls)
            .push(
                HStack::new(18.0)
                    .push(VStack::new(8.0).push(pie_canvas).push(Text::new(last_pie.get()).font_size(12.0)))
                    .push(right_col.flex_grow(1.0)),
            )
            .pad(20.0)
    });
}
