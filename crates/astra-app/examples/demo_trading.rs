//! Live Demo: Trading Terminal & Order Book
//! (OHLCV Candlesticks + SMA/VWAP, L2 DOM Ladder, Cumulative Depth Chart, Order Ticket & PnL Blotter).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_trading`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_candles() -> CandlestickChartState {
    let raw = [
        (94_420.0, 94_580.0, 94_310.0, 94_520.0, 140.0),
        (94_520.0, 94_690.0, 94_480.0, 94_640.0, 185.0),
        (94_640.0, 94_720.0, 94_510.0, 94_550.0, 160.0),
        (94_550.0, 94_610.0, 94_380.0, 94_410.0, 210.0),
        (94_410.0, 94_660.0, 94_390.0, 94_620.0, 250.0),
        (94_620.0, 94_840.0, 94_590.0, 94_810.0, 310.0),
        (94_810.0, 94_920.0, 94_720.0, 94_760.0, 195.0),
        (94_760.0, 94_980.0, 94_740.0, 94_950.0, 275.0),
        (94_950.0, 95_120.0, 94_890.0, 95_080.0, 340.0),
        (95_080.0, 95_190.0, 94_960.0, 94_990.0, 220.0),
        (94_990.0, 95_140.0, 94_910.0, 95_110.0, 265.0),
        (95_110.0, 95_280.0, 95_060.0, 95_240.0, 390.0),
        (95_240.0, 95_310.0, 95_120.0, 95_180.0, 230.0),
        (95_180.0, 95_360.0, 95_150.0, 95_320.0, 315.0),
        (95_320.0, 95_420.0, 95_210.0, 95_260.0, 205.0),
        (95_260.0, 95_490.0, 95_240.0, 95_440.0, 410.0),
    ];
    let candles = raw
        .iter()
        .enumerate()
        .map(|(i, &(o, h, l, c, v))| {
            let minutes = 13 * 60 + i * 5;
            let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
            Candle::new(time, o, h, l, c, v)
        })
        .collect();
    let mut state = CandlestickChartState::new("BTC-USD", Timeframe::M5, candles);
    state.crosshair_index = Some(15);
    state
}

fn seed_book() -> OrderBookState {
    let mut book = OrderBookState::new("BTC-USD", 5.0);
    for i in 0..6 {
        let p = 95_435.0 - i as f64 * 10.0;
        book.upsert_level(OrderSide::Bid, p, 1.4 + i as f64 * 0.85, 3 + i as u32 * 2);
        let a = 95_445.0 + i as f64 * 10.0;
        book.upsert_level(OrderSide::Ask, a, 1.2 + i as f64 * 0.90, 2 + i as u32 * 2);
    }
    book.apply_market_trade(OrderSide::Bid, 0.35, "13:37:52");
    book.apply_market_trade(OrderSide::Ask, 0.20, "13:37:58");
    book
}

fn seed_desk() -> TradingDeskState {
    let mut desk = TradingDeskState::new("BTC-USD", 95_440.0, 250_000.0);
    desk.ticket.order_type = OrderType::Market;
    desk.ticket.quantity = 0.50;
    desk.submit_ticket(95_120.0);
    desk.update_mark_price("BTC-USD", 95_440.0);
    desk.ticket.quantity = 0.25;
    desk
}

fn toolbar_view(
    chart: Rc<RefCell<CandlestickChartState>>,
    book: Rc<RefCell<OrderBookState>>,
    desk: Rc<RefCell<TradingDeskState>>,
    bump: impl Fn() + Copy + 'static,
) -> impl View {
    HStack::new(8.0)
        .push(button("Simulate Bull Tick").style(ButtonStyle::Primary).on_click({
            let chart = Rc::clone(&chart);
            let book = Rc::clone(&book);
            let desk = Rc::clone(&desk);
            move || {
                let mut ch = chart.borrow_mut();
                let last = ch.last_price().unwrap_or(95_440.0);
                let next = last + 45.0;
                let idx = ch.candles.len();
                ch.candles.push(Candle::new(format!("14:{idx:02}"), last, next + 20.0, last - 10.0, next, 290.0));
                if ch.candles.len() > 24 {
                    ch.candles.remove(0);
                }
                ch.crosshair_index = Some(ch.candles.len() - 1);

                let mut bk = book.borrow_mut();
                bk.apply_market_trade(OrderSide::Bid, 0.40, format!("14:{idx:02}:12"));
                bk.upsert_level(OrderSide::Bid, next - 5.0, 2.2, 5);
                bk.upsert_level(OrderSide::Ask, next + 5.0, 1.9, 4);

                let mut dk = desk.borrow_mut();
                dk.ticket.limit_price = next;
                dk.update_mark_price("BTC-USD", next);
                bump();
            }
        }))
        .push(button("Simulate Bear Tick").style(ButtonStyle::Secondary).on_click({
            let chart = Rc::clone(&chart);
            let book = Rc::clone(&book);
            let desk = Rc::clone(&desk);
            move || {
                let mut ch = chart.borrow_mut();
                let last = ch.last_price().unwrap_or(95_440.0);
                let next = (last - 40.0).max(1000.0);
                let idx = ch.candles.len();
                ch.candles.push(Candle::new(format!("14:{idx:02}"), last, last + 15.0, next - 25.0, next, 320.0));
                if ch.candles.len() > 24 {
                    ch.candles.remove(0);
                }
                ch.crosshair_index = Some(ch.candles.len() - 1);

                let mut bk = book.borrow_mut();
                bk.apply_market_trade(OrderSide::Ask, 0.55, format!("14:{idx:02}:44"));
                bk.upsert_level(OrderSide::Bid, next - 5.0, 2.4, 6);
                bk.upsert_level(OrderSide::Ask, next + 5.0, 2.1, 5);

                let mut dk = desk.borrow_mut();
                dk.ticket.limit_price = next;
                dk.update_mark_price("BTC-USD", next);
                bump();
            }
        }))
        .push(button("Toggle SMA9").style(ButtonStyle::Secondary).on_click({
            let chart = Rc::clone(&chart);
            move || {
                chart.borrow_mut().toggle_overlay(ChartOverlay::Sma9);
                bump();
            }
        }))
        .push(button("Toggle VWAP").style(ButtonStyle::Secondary).on_click({
            let chart = Rc::clone(&chart);
            move || {
                chart.borrow_mut().toggle_overlay(ChartOverlay::Vwap);
                bump();
            }
        }))
}

fn ticket_controls_view(
    chart: Rc<RefCell<CandlestickChartState>>,
    book: Rc<RefCell<OrderBookState>>,
    desk: Rc<RefCell<TradingDeskState>>,
    bump: impl Fn() + Copy + 'static,
) -> impl View {
    HStack::new(6.0)
        .push(button("BUY / SELL").style(ButtonStyle::Secondary).on_click({
            let desk = Rc::clone(&desk);
            move || {
                let mut dk = desk.borrow_mut();
                dk.ticket.side = match dk.ticket.side {
                    OrderSide::Bid => OrderSide::Ask,
                    OrderSide::Ask => OrderSide::Bid,
                };
                bump();
            }
        }))
        .push(button("MKT / LMT").style(ButtonStyle::Secondary).on_click({
            let desk = Rc::clone(&desk);
            move || {
                let mut dk = desk.borrow_mut();
                dk.ticket.order_type = match dk.ticket.order_type {
                    OrderType::Market => OrderType::Limit,
                    OrderType::Limit | OrderType::StopLimit => OrderType::Market,
                };
                bump();
            }
        }))
        .push(button("+0.25 Qty").style(ButtonStyle::Secondary).on_click({
            let desk = Rc::clone(&desk);
            move || {
                desk.borrow_mut().ticket.quantity += 0.25;
                bump();
            }
        }))
        .push(button("Submit Order").style(ButtonStyle::Primary).on_click({
            let chart = Rc::clone(&chart);
            let book = Rc::clone(&book);
            let desk = Rc::clone(&desk);
            move || {
                let mark = chart.borrow().last_price().unwrap_or(95_440.0);
                let order = desk.borrow_mut().submit_ticket(mark);
                if order.status == OrderStatus::Filled {
                    book.borrow_mut().apply_market_trade(order.side, order.quantity, "14:05:00");
                }
                bump();
            }
        }))
}

fn main() {
    let tick = signal(0_u64);
    let chart = Rc::new(RefCell::new(seed_candles()));
    let book = Rc::new(RefCell::new(seed_book()));
    let desk = Rc::new(RefCell::new(seed_desk()));
    let order_qty = signal("0.25".to_owned());

    let cfg = AppConfig::default()
        .title("Astra UI — Trading Terminal & Order Book")
        .size(1280.0, 780.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let ch_draw = Rc::clone(&chart);
        let ch_ptr = Rc::clone(&chart);
        let candle_canvas = interactive_canvas_view(
            "trading_candlestick_canvas",
            720.0,
            340.0,
            move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_candlestick_chart(&mut ctx, &ch_draw.borrow(), &ThemeTokens::dark());
            },
            move |ev| {
                let x = match ev {
                    CanvasPointerEvent::Down { x, .. } | CanvasPointerEvent::Move { x, .. } => x,
                    _ => return,
                };
                let mut c = ch_ptr.borrow_mut();
                if let Some(idx) = hit_test_candle(&c, x, Rect::new(0.0, 0.0, 720.0, 340.0)) {
                    c.crosshair_index = Some(idx);
                    bump();
                }
            },
        );

        let bk_draw = Rc::clone(&book);
        let depth_canvas = canvas_view("trading_depth_canvas", 720.0, 150.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_depth_chart(&mut ctx, &bk_draw.borrow(), &ThemeTokens::dark());
        });

        let left_col = VStack::new(10.0)
            .push(candle_canvas)
            .push(depth_canvas)
            .push(positions_blotter_view(&desk.borrow(), &theme));

        if let Ok(q) = order_qty.get().trim().parse::<f64>() {
            if q.is_finite() && q > 0.0 {
                desk.borrow_mut().ticket.quantity = q;
            }
        }
        let market = HStack::new(10.)
            .push(order_book_ladder_view(&book.borrow(), &theme))
            .push(trade_tape_view(&book.borrow(), &theme));
        let right_col = VStack::new(10.0)
            .push(market)
            .push(order_ticket_view(&desk.borrow().ticket, &theme))
            .push(text_field_bind("Order qty (e.g. 0.25)", order_qty).fill_width())
            .push(ticket_controls_view(
                Rc::clone(&chart),
                Rc::clone(&book),
                Rc::clone(&desk),
                bump,
            ));

        container(
            VStack::new(10.0)
                .push(Text::new("Trading Terminal & L2 Order Book (BTC-USD)").font_size(17.0))
                .push(toolbar_view(Rc::clone(&chart), Rc::clone(&book), Rc::clone(&desk), bump))
                .push(HStack::new(12.0).push(left_col).push(right_col)),
        )
        .pad(14.0)
        .background(theme.background)
    });
}
