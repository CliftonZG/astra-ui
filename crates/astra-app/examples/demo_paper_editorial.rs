//! Live Demo: Physical Paper, Editorial & Ticket Metaphors
//! (Cover-Flow / Rolodex Perspective Strip, Draggable Corkboard Sticky Notes,
//! Perforated Boarding Pass Ticket, and Two-Page Book Spread with Page-Peel).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_paper_editorial`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra::ui_widgets::paper_editorial::{
    book_spread_view, corkboard_notes_view, cover_flow_view, paint_boarding_pass, BoardingPassSpec,
    BookSpreadSpec, CorkboardSpec, CoverFlowSpec,
};
use astra_app::{run_app, AppConfig};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let cover_idx = signal(2_usize);
    let notes = Rc::new(RefCell::new(CorkboardSpec::default().notes));
    let book_page = signal(12_usize);
    let seat_idx = signal(0_usize);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — Physical Paper, Editorial & Ticket Metaphors")
        .size(920.0, 560.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let seats = ["12A", "14F", "02K", "08C"];
        let seat = seats[seat_idx.get() % seats.len()];

        let cover_flow = cover_flow_view(
            "cover_flow_strip",
            (420.0, 190.0),
            CoverFlowSpec {
                selected: cover_idx.get(),
                ..CoverFlowSpec::default()
            },
            move |idx| cover_idx.set(idx),
        );

        let notes_for_cb = notes.clone();
        let corkboard = corkboard_notes_view(
            "corkboard_notes",
            (420.0, 190.0),
            CorkboardSpec {
                notes: notes.borrow().clone(),
            },
            move |idx, pos| {
                if let Some(n) = notes_for_cb.borrow_mut().get_mut(idx) {
                    n.pos = pos;
                }
                tick.set(tick.get() + 1);
            },
        );

        let seat_owned = seat.to_string();
        let ticket = canvas_view("boarding_pass_card", 420.0, 136.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_boarding_pass(
                &mut ctx,
                &BoardingPassSpec {
                    seat: seat_owned.clone(),
                    ..BoardingPassSpec::default()
                },
            );
        });

        let book = book_spread_view(
            "book_spread",
            (420.0, 176.0),
            BookSpreadSpec {
                page: book_page.get(),
                ..BookSpreadSpec::default()
            },
            move |p| book_page.set(p),
        );

        let seat_btn = button("Cycle Seat")
            .on_click(move || seat_idx.set(seat_idx.get() + 1))
            .background(Color::rgba(0.16, 0.24, 0.40, 1.0))
            .foreground(Color::rgba(0.95, 0.97, 1.0, 1.0));

        let status = format!(
            "Card #{}/5  |  Book pp. {}-{}  |  Seat {}",
            cover_idx.get() + 1,
            book_page.get(),
            book_page.get() + 1,
            seat
        );

        VStack::new(16.0)
            .push(
                HStack::new(12.0)
                    .push(txt!("Physical Paper, Editorial & Tickets").font_size(19.0).bold())
                    .push(spacer())
                    .push(txt!("{}", status).font_size(11.5).foreground(theme.accent)),
            )
            .push(
                HStack::new(16.0)
                    .push(cover_flow)
                    .push(corkboard),
            )
            .push(
                HStack::new(16.0)
                    .push(
                        VStack::new(10.0)
                            .push(ticket)
                            .push(
                                HStack::new(10.0)
                                    .push(seat_btn)
                                    .push(
                                        txt!("Flip cover-flow, drag sticky notes, or click book pages.")
                                            .font_size(11.0)
                                            .foreground(Color::rgba(0.68, 0.72, 0.78, 1.0)),
                                    ),
                            ),
                    )
                    .push(book),
            )
            .padding(20.0)
            .background(Color::rgba(0.04, 0.05, 0.07, 1.0))
            .fill_max_size()
    })
}
