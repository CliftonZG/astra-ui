//! Trading Terminal & Order Book Suite (L2 DOM Ladder, Depth Chart, OHLCV Candlesticks, Execution Blotter).

pub mod chart;
pub mod execution;
pub mod order_book;

pub use chart::{
    compute_sma, compute_vwap, hit_test_candle, paint_candlestick_chart, Candle,
    CandlestickChartState, ChartOverlay, Timeframe,
};
pub use execution::{
    order_ticket_view, positions_blotter_view, OrderStatus, OrderTicket, OrderType, Position,
    TradingDeskState, WorkingOrder,
};
pub use order_book::{
    order_book_ladder_view, paint_depth_chart, trade_tape_view, OrderBookState, OrderSide,
    PriceLevel, TradeFill,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn order_book_spread_depth_and_paint_work() {
        let mut book = OrderBookState::new("BTC-USD", 0.5);
        book.upsert_level(OrderSide::Bid, 95_000.0, 2.5, 4);
        book.upsert_level(OrderSide::Bid, 94_995.0, 4.0, 7);
        book.upsert_level(OrderSide::Ask, 95_005.0, 1.8, 3);
        book.upsert_level(OrderSide::Ask, 95_010.0, 3.2, 5);

        assert_eq!(book.best_bid(), Some(95_000.0));
        assert_eq!(book.best_ask(), Some(95_005.0));
        assert_eq!(book.spread(), Some(5.0));
        let (bids, asks) = book.depth_curves();
        assert_eq!(bids.last().map(|(_, d)| *d), Some(6.5));
        assert_eq!(asks.last().map(|(_, d)| *d), Some(5.0));

        assert_eq!(book.apply_market_trade(OrderSide::Bid, 1.0, "13:40:01"), Some(95_005.0));
        assert_eq!(book.recent_trades.len(), 1);

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 420.0, 180.0), &mut dl, None);
            paint_depth_chart(&mut ctx, &book, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn candlestick_sma_vwap_and_paint_work() {
        let candles: Vec<Candle> = (0..12)
            .map(|i| {
                let base = 100.0 + i as f64 * 1.5;
                Candle::new(format!("10:{i:02}"), base, base + 2.0, base - 1.0, base + 1.0, 100.0 + i as f64 * 10.0)
            })
            .collect();
        let sma = compute_sma(&candles, 5);
        assert!(sma[3].is_none());
        assert!(sma[4].is_some());
        let vwap = compute_vwap(&candles);
        assert_eq!(vwap.len(), 12);

        let state = CandlestickChartState::new("NVDA", Timeframe::M5, candles);
        let rect = Rect::new(0.0, 0.0, 640.0, 320.0);
        assert!(hit_test_candle(&state, 120.0, rect).is_some());

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_candlestick_chart(&mut ctx, &state, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn order_ticket_execution_and_pnl_work() {
        let mut desk = TradingDeskState::new("BTC-USD", 95_000.0, 100_000.0);
        desk.ticket.order_type = OrderType::Market;
        desk.ticket.quantity = 0.5;
        let fill = desk.submit_ticket(95_000.0);
        assert_eq!(fill.status, OrderStatus::Filled);
        assert_eq!(desk.positions.len(), 1);

        desk.update_mark_price("BTC-USD", 96_000.0);
        assert!((desk.total_unrealized_pnl() - 500.0).abs() < 1e-6);
        assert!((desk.total_equity() - 100_500.0).abs() < 1e-6);

        desk.ticket.order_type = OrderType::Limit;
        let resting = desk.submit_ticket(96_000.0);
        assert_eq!(resting.status, OrderStatus::Working);
        assert!(desk.cancel_order(resting.id));
    }
}
