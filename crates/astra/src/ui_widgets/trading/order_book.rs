//! L2 Order Book (DOM Ladder), Depth Chart, and Time & Sales Trade Tape.

use crate::ui::{container, hstack, vstack};
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Order / trade side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSide {
    Bid,
    Ask,
}

impl OrderSide {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bid => "BUY",
            Self::Ask => "SELL",
        }
    }
}

/// Cumulative `(price, size)` depth curve.
pub type DepthCurve = Vec<(f64, f64)>;

/// One aggregated L2 price level.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceLevel {
    pub price: f64,
    pub size: f64,
    pub orders: u32,
}

/// One executed print in the trade tape.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeFill {
    pub id: u64,
    pub price: f64,
    pub size: f64,
    pub side: OrderSide,
    pub timestamp: String,
}

/// Stateful Level-2 Order Book + recent trade tape.
#[derive(Debug, Clone)]
pub struct OrderBookState {
    pub symbol: String,
    pub bids: Vec<PriceLevel>,
    pub asks: Vec<PriceLevel>,
    pub recent_trades: Vec<TradeFill>,
    pub tick_size: f64,
    pub selected_price: Option<f64>,
    next_trade_id: u64,
}

impl OrderBookState {
    #[must_use]
    pub fn new(symbol: impl Into<String>, tick_size: f64) -> Self {
        Self {
            symbol: symbol.into(),
            bids: Vec::new(),
            asks: Vec::new(),
            recent_trades: Vec::new(),
            tick_size: tick_size.max(0.0001),
            selected_price: None,
            next_trade_id: 1,
        }
    }

    /// Inserts or merges a price level and maintains sorted book order.
    pub fn upsert_level(&mut self, side: OrderSide, price: f64, size: f64, orders: u32) {
        let levels = match side {
            OrderSide::Bid => &mut self.bids,
            OrderSide::Ask => &mut self.asks,
        };
        if let Some(existing) = levels.iter_mut().find(|l| (l.price - price).abs() < 1e-9) {
            existing.size = size.max(0.0);
            existing.orders = orders;
        } else if size > 0.0 {
            levels.push(PriceLevel { price, size, orders });
        }
        levels.retain(|l| l.size > 1e-9);
        match side {
            OrderSide::Bid => levels.sort_by(|a, b| b.price.total_cmp(&a.price)),
            OrderSide::Ask => levels.sort_by(|a, b| a.price.total_cmp(&b.price)),
        }
    }

    #[must_use]
    pub fn best_bid(&self) -> Option<f64> {
        self.bids.first().map(|l| l.price)
    }

    #[must_use]
    pub fn best_ask(&self) -> Option<f64> {
        self.asks.first().map(|l| l.price)
    }

    #[must_use]
    pub fn spread(&self) -> Option<f64> {
        Some(self.best_ask()? - self.best_bid()?)
    }

    #[must_use]
    pub fn mid_price(&self) -> Option<f64> {
        Some((self.best_bid()? + self.best_ask()?) * 0.5)
    }

    /// Returns `(bid_curve, ask_curve)` as `(price, cumulative_size)` pairs.
    #[must_use]
    pub fn depth_curves(&self) -> (DepthCurve, DepthCurve) {
        let mut bid_acc = 0.0;
        let bids = self
            .bids
            .iter()
            .map(|l| {
                bid_acc += l.size;
                (l.price, bid_acc)
            })
            .collect();
        let mut ask_acc = 0.0;
        let asks = self
            .asks
            .iter()
            .map(|l| {
                ask_acc += l.size;
                (l.price, ask_acc)
            })
            .collect();
        (bids, asks)
    }

    /// Simulates an aggressive market sweep against the opposite side of the book.
    pub fn apply_market_trade(&mut self, aggressor: OrderSide, size: f64, timestamp: impl Into<String>) -> Option<f64> {
        let book = match aggressor {
            OrderSide::Bid => &mut self.asks,
            OrderSide::Ask => &mut self.bids,
        };
        let top = book.first_mut()?;
        let exec_price = top.price;
        let filled = size.min(top.size);
        top.size -= filled;
        if top.size <= 1e-9 {
            book.remove(0);
        }
        let id = self.next_trade_id;
        self.next_trade_id += 1;
        self.recent_trades.insert(
            0,
            TradeFill {
                id,
                price: exec_price,
                size: filled,
                side: aggressor,
                timestamp: timestamp.into(),
            },
        );
        self.recent_trades.truncate(24);
        Some(exec_price)
    }
}

/// Paints a stepped bid/ask cumulative depth chart onto `ctx`.
pub fn paint_depth_chart(ctx: &mut DrawCtx<'_>, book: &OrderBookState, _theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.07, 0.08, 0.11, 1.0), 8.0);

    let (bids, asks) = book.depth_curves();
    let max_depth = bids
        .last()
        .map(|(_, d)| *d)
        .unwrap_or(0.0)
        .max(asks.last().map(|(_, d)| *d).unwrap_or(0.0))
        .max(1.0);

    let pad_x = 12.0;
    let pad_top = 24.0;
    let pad_bot = 16.0;
    let plot_w = (w - pad_x * 2.0).max(40.0);
    let plot_h = (h - pad_top - pad_bot).max(30.0);
    let mid_x = pad_x + plot_w * 0.5;

    ctx.text(pad_x, 5.0, plot_w, 16.0, format!("{} Depth Chart", book.symbol), 11.5, Color::rgba(0.84, 0.88, 0.94, 1.0));
    ctx.line(mid_x, pad_top, mid_x, pad_top + plot_h, 1.0, Color::rgba(0.35, 0.39, 0.48, 0.7));

    // Bid side (left half, green).
    let bid_col = Color::rgba(0.16, 0.76, 0.48, 0.35);
    let bid_line = Color::rgba(0.22, 0.86, 0.56, 0.95);
    let n_bids = bids.len().max(1) as f32;
    for (i, (_, cum)) in bids.iter().enumerate() {
        let bw = (plot_w * 0.5) / n_bids;
        let x = mid_x - (i as f32 + 1.0) * bw;
        let bh = ((*cum / max_depth) as f32 * plot_h).max(2.0);
        let y = pad_top + plot_h - bh;
        ctx.rounded_rect(x, y, (bw - 1.0).max(2.0), bh, 1.0, bid_col);
        ctx.line(x, y, x + bw, y, 1.5, bid_line);
    }

    // Ask side (right half, red).
    let ask_col = Color::rgba(0.90, 0.28, 0.34, 0.35);
    let ask_line = Color::rgba(0.96, 0.36, 0.42, 0.95);
    let n_asks = asks.len().max(1) as f32;
    for (i, (_, cum)) in asks.iter().enumerate() {
        let bw = (plot_w * 0.5) / n_asks;
        let x = mid_x + i as f32 * bw;
        let bh = ((*cum / max_depth) as f32 * plot_h).max(2.0);
        let y = pad_top + plot_h - bh;
        ctx.rounded_rect(x + 1.0, y, (bw - 1.0).max(2.0), bh, 1.0, ask_col);
        ctx.line(x, y, x + bw, y, 1.5, ask_line);
    }
}

/// Renders a compact L2 Order Book DOM ladder.
#[must_use]
pub fn order_book_ladder_view(book: &OrderBookState, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(4.0)
        .push(Text::new(format!("Order Book — {}", book.symbol)).font_size(13.0))
        .push(Text::new("Price          Size       Orders").font_size(10.5));

    for ask in book.asks.iter().take(6).rev() {
        col = col.push(
            container(
                hstack(12.0)
                    .push(Text::new(format!("{:.2}", ask.price)).font_size(11.5))
                    .push(Text::new(format!("{:.3}", ask.size)).font_size(11.5))
                    .push(Text::new(format!("({})", ask.orders)).font_size(10.5)),
            )
            .pad(4.0)
            .rounded(4.0)
            .background(Color::rgba(0.42, 0.14, 0.18, 0.55)),
        );
    }

    let spread_txt = match (book.mid_price(), book.spread()) {
        (Some(mid), Some(sp)) => format!("Mid {mid:.2}  •  Spread {sp:.2}"),
        _ => "Spread —".into(),
    };
    col = col.push(
        container(Text::new(spread_txt).font_size(11.0))
            .pad(5.0)
            .rounded(4.0)
            .background(theme.background),
    );

    for bid in book.bids.iter().take(6) {
        col = col.push(
            container(
                hstack(12.0)
                    .push(Text::new(format!("{:.2}", bid.price)).font_size(11.5))
                    .push(Text::new(format!("{:.3}", bid.size)).font_size(11.5))
                    .push(Text::new(format!("({})", bid.orders)).font_size(10.5)),
            )
            .pad(4.0)
            .rounded(4.0)
            .background(Color::rgba(0.12, 0.36, 0.24, 0.55)),
        );
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders recent executed prints (Time & Sales tape).
#[must_use]
pub fn trade_tape_view(book: &OrderBookState, theme: &ThemeTokens) -> impl View {
    let mut col = vstack(4.0).push(Text::new("Recent Trades").font_size(13.0));
    if book.recent_trades.is_empty() {
        col = col.push(Text::new("Waiting for fills...").font_size(11.0));
    }
    for tr in book.recent_trades.iter().take(8) {
        let tint = match tr.side {
            OrderSide::Bid => Color::rgba(0.14, 0.36, 0.24, 0.45),
            OrderSide::Ask => Color::rgba(0.40, 0.14, 0.18, 0.45),
        };
        col = col.push(
            container(
                hstack(10.0)
                    .push(Text::new(tr.side.label()).font_size(10.5))
                    .push(Text::new(format!("{:.2}", tr.price)).font_size(11.5))
                    .push(Text::new(format!("{:.3}", tr.size)).font_size(11.0))
                    .push(Text::new(&tr.timestamp).font_size(10.0)),
            )
            .pad(4.0)
            .rounded(4.0)
            .background(tint),
        );
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
