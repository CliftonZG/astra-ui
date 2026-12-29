//! Order Entry Ticket, Working Orders Blotter, and Open Positions / PnL Tracker.

use crate::ui::{container, hstack, vstack};
use crate::ui_widgets::trading::order_book::OrderSide;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Order execution type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderType {
    Market,
    Limit,
    StopLimit,
}

impl OrderType {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Market => "MARKET",
            Self::Limit => "LIMIT",
            Self::StopLimit => "STOP-LIMIT",
        }
    }
}

/// Lifecycle status of a submitted order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStatus {
    Working,
    Filled,
    Cancelled,
}

/// Draft order entry ticket.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderTicket {
    pub symbol: String,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub limit_price: f64,
    pub quantity: f64,
    pub reduce_only: bool,
}

impl OrderTicket {
    #[must_use]
    pub fn new(symbol: impl Into<String>, limit_price: f64, quantity: f64) -> Self {
        Self {
            symbol: symbol.into(),
            side: OrderSide::Bid,
            order_type: OrderType::Limit,
            limit_price,
            quantity,
            reduce_only: false,
        }
    }

    #[must_use]
    pub fn estimated_notional(&self) -> f64 {
        self.limit_price * self.quantity
    }
}

/// Open trading position with mark-to-market PnL.
#[derive(Debug, Clone, PartialEq)]
pub struct Position {
    pub symbol: String,
    /// Positive = long, negative = short.
    pub quantity: f64,
    pub avg_entry: f64,
    pub mark_price: f64,
    pub realized_pnl: f64,
}

impl Position {
    #[must_use]
    pub fn unrealized_pnl(&self) -> f64 {
        (self.mark_price - self.avg_entry) * self.quantity
    }

    #[must_use]
    pub fn notional(&self) -> f64 {
        self.mark_price * self.quantity.abs()
    }
}

/// Submitted order record displayed in the blotter.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkingOrder {
    pub id: u64,
    pub symbol: String,
    pub side: OrderSide,
    pub order_type: OrderType,
    pub price: f64,
    pub quantity: f64,
    pub status: OrderStatus,
}

/// Desk portfolio state combining order entry, working blotter, and open positions.
#[derive(Debug, Clone)]
pub struct TradingDeskState {
    pub ticket: OrderTicket,
    pub positions: Vec<Position>,
    pub orders: Vec<WorkingOrder>,
    pub cash_balance: f64,
    next_order_id: u64,
}

impl TradingDeskState {
    #[must_use]
    pub fn new(symbol: impl Into<String>, initial_price: f64, cash_balance: f64) -> Self {
        Self {
            ticket: OrderTicket::new(symbol, initial_price, 1.0),
            positions: Vec::new(),
            orders: Vec::new(),
            cash_balance,
            next_order_id: 1,
        }
    }

    /// Submits the current `ticket` (Market orders fill immediately at `mark_price`; Limit orders rest as Working).
    pub fn submit_ticket(&mut self, mark_price: f64) -> WorkingOrder {
        let id = self.next_order_id;
        self.next_order_id += 1;
        let is_market = self.ticket.order_type == OrderType::Market;
        let exec_price = if is_market { mark_price } else { self.ticket.limit_price };
        let status = if is_market { OrderStatus::Filled } else { OrderStatus::Working };

        let order = WorkingOrder {
            id,
            symbol: self.ticket.symbol.clone(),
            side: self.ticket.side,
            order_type: self.ticket.order_type,
            price: exec_price,
            quantity: self.ticket.quantity,
            status,
        };
        self.orders.insert(0, order.clone());

        if is_market {
            let signed_qty = match self.ticket.side {
                OrderSide::Bid => self.ticket.quantity,
                OrderSide::Ask => -self.ticket.quantity,
            };
            self.apply_fill(&self.ticket.symbol.clone(), signed_qty, exec_price);
        }
        order
    }

    fn apply_fill(&mut self, symbol: &str, signed_qty: f64, fill_price: f64) {
        if let Some(pos) = self.positions.iter_mut().find(|p| p.symbol == symbol) {
            let new_qty = pos.quantity + signed_qty;
            if pos.quantity.signum() == signed_qty.signum() || pos.quantity.abs() < 1e-9 {
                let total_abs = pos.quantity.abs() + signed_qty.abs();
                if total_abs > 1e-9 {
                    pos.avg_entry = (pos.avg_entry * pos.quantity.abs() + fill_price * signed_qty.abs()) / total_abs;
                }
            } else {
                let closed = signed_qty.abs().min(pos.quantity.abs());
                let pnl = (fill_price - pos.avg_entry) * closed * pos.quantity.signum();
                pos.realized_pnl += pnl;
                self.cash_balance += pnl;
                if new_qty.abs() > 1e-9 && new_qty.signum() != pos.quantity.signum() {
                    pos.avg_entry = fill_price;
                }
            }
            pos.quantity = new_qty;
            pos.mark_price = fill_price;
            self.positions.retain(|p| p.quantity.abs() > 1e-9);
        } else if signed_qty.abs() > 1e-9 {
            self.positions.push(Position {
                symbol: symbol.to_string(),
                quantity: signed_qty,
                avg_entry: fill_price,
                mark_price: fill_price,
                realized_pnl: 0.0,
            });
        }
    }

    pub fn update_mark_price(&mut self, symbol: &str, mark_price: f64) {
        for pos in &mut self.positions {
            if pos.symbol == symbol {
                pos.mark_price = mark_price;
            }
        }
    }

    pub fn cancel_order(&mut self, id: u64) -> bool {
        if let Some(o) = self.orders.iter_mut().find(|o| o.id == id && o.status == OrderStatus::Working) {
            o.status = OrderStatus::Cancelled;
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn total_unrealized_pnl(&self) -> f64 {
        self.positions.iter().map(Position::unrealized_pnl).sum()
    }

    #[must_use]
    pub fn total_equity(&self) -> f64 {
        self.cash_balance + self.total_unrealized_pnl()
    }
}

/// Renders the Order Entry Ticket summary card.
#[must_use]
pub fn order_ticket_view(ticket: &OrderTicket, theme: &ThemeTokens) -> impl View {
    let side_bg = match ticket.side {
        OrderSide::Bid => Color::rgba(0.14, 0.44, 0.28, 0.85),
        OrderSide::Ask => Color::rgba(0.54, 0.16, 0.22, 0.85),
    };
    let col = vstack(6.0)
        .push(Text::new(format!("Order Ticket — {}", ticket.symbol)).font_size(13.0))
        .push(
            hstack(8.0)
                .push(container(Text::new(ticket.side.label()).font_size(11.5)).pad(5.0).rounded(4.0).background(side_bg))
                .push(container(Text::new(ticket.order_type.label()).font_size(11.5)).pad(5.0).rounded(4.0).background(theme.background)),
        )
        .push(Text::new(format!("Price: ${:.2}   Qty: {:.2}", ticket.limit_price, ticket.quantity)).font_size(12.0))
        .push(Text::new(format!("Est. Notional: ${:.2}", ticket.estimated_notional())).font_size(11.5));

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}

/// Renders open positions, unrealized PnL, and working orders blotter.
#[must_use]
pub fn positions_blotter_view(desk: &TradingDeskState, theme: &ThemeTokens) -> impl View {
    let upnl = desk.total_unrealized_pnl();
    let pnl_sign = if upnl >= 0.0 { "+" } else { "" };
    let mut col = vstack(6.0)
        .push(Text::new(format!(
            "Account Equity: ${:.2}   uPnL: {pnl_sign}${upnl:.2}",
            desk.total_equity()
        )).font_size(12.5))
        .push(Text::new("Open Positions").font_size(12.0));

    if desk.positions.is_empty() {
        col = col.push(Text::new("Flat — no open positions").font_size(11.0));
    }
    for p in &desk.positions {
        let pnl = p.unrealized_pnl();
        let tint = if pnl >= 0.0 {
            Color::rgba(0.14, 0.36, 0.24, 0.45)
        } else {
            Color::rgba(0.42, 0.14, 0.18, 0.45)
        };
        col = col.push(
            container(Text::new(format!(
                "{}  qty:{:+.2}  avg:{:.2}  mark:{:.2}  uPnL:{:+.2}",
                p.symbol, p.quantity, p.avg_entry, p.mark_price, pnl
            )).font_size(11.0))
            .pad(5.0)
            .rounded(4.0)
            .background(tint),
        );
    }

    col = col.push(Text::new(format!("Recent Orders ({})", desk.orders.len())).font_size(12.0));
    for o in desk.orders.iter().take(4) {
        col = col.push(
            container(Text::new(format!(
                "#{} {} {} {:.2} @ {:.2} [{:?}]",
                o.id, o.side.label(), o.order_type.label(), o.quantity, o.price, o.status
            )).font_size(10.5))
            .pad(4.0)
            .rounded(4.0)
            .background(theme.background),
        );
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
