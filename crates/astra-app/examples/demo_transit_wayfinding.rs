//! Live Demo: Transit, Wayfinding & Venue Metaphors
//! (Subway Schematic Map, Cinema Seat-Map Selector, Solari Split-Flap Departure Board,
//! and Illuminated Elevator Floor Call Panel).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_transit_wayfinding`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::transit_wayfinding::{
    elevator_panel_view, paint_solari_board, seat_map_view, subway_map_view, ElevatorPanelSpec,
    SeatMapSpec, SeatState, SolariBoardSpec, SubwayMapSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let station = signal(2_usize);
    let seats = Rc::new(RefCell::new(SeatMapSpec::default().seats));
    let cur_floor = signal(7_i32);
    let target_floor = signal(12_i32);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Transit, Wayfinding & Venue Metaphors")
        .size(940.0, 560.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let st_names = SubwayMapSpec::default().stations;
        let active_name = st_names.get(station.get()).cloned().unwrap_or_default();

        let subway = subway_map_view(
            "metro_line_map",
            (430.0, 170.0),
            SubwayMapSpec {
                active_station: station.get(),
                stations: st_names,
            },
            move |idx| station.set(idx),
        );

        let seats_for_cb = seats.clone();
        let seat_map = seat_map_view(
            "cinema_seat_map",
            (430.0, 210.0),
            SeatMapSpec {
                seats: seats.borrow().clone(),
                ..SeatMapSpec::default()
            },
            move |idx| {
                let mut s = seats_for_cb.borrow_mut();
                if let Some(slot) = s.get_mut(idx) {
                    *slot = match *slot {
                        SeatState::Available | SeatState::Vip => SeatState::Selected,
                        SeatState::Selected => SeatState::Available,
                        SeatState::Occupied => SeatState::Occupied,
                    };
                }
                tick.set(tick.get() + 1);
            },
        );

        let solari = canvas_view("solari_board", 430.0, 170.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_solari_board(&mut ctx, &SolariBoardSpec::default());
        });

        let elevator = elevator_panel_view(
            "elevator_panel",
            (170.0, 210.0),
            ElevatorPanelSpec {
                current_floor: cur_floor.get(),
                target_floor: target_floor.get(),
                ..ElevatorPanelSpec::default()
            },
            move |fl| target_floor.set(fl),
        );

        let arrive_btn = button("Move Elevator")
            .on_click(move || cur_floor.set(target_floor.get()))
            .background(Color::rgba(0.18, 0.22, 0.28, 1.0))
            .foreground(Color::rgba(0.96, 0.97, 0.99, 1.0));

        let sel_count = seats.borrow().iter().filter(|&&s| s == SeatState::Selected).count();
        let status = format!(
            "Station: {}  |  Seats: {}  |  Elevator: F{} -> F{}",
            active_name,
            sel_count,
            cur_floor.get(),
            target_floor.get()
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Transit, Wayfinding & Venues").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(subway)
                    .push(solari),
            )
            .push(
                HStack::new(16.0)
                    .push(seat_map)
                    .push(elevator)
                    .push(
                        VStack::new(10.0)
                            .push(txt!("Wayfinding Controls").font_size(14.0).bold())
                            .push(
                                txt!("Click metro stations, toggle cinema seats, or call any floor.")
                                    .font_size(11.0)
                                    .foreground(Color::rgba(0.76, 0.80, 0.86, 1.0)),
                            )
                            .push(arrive_btn),
                    ),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
