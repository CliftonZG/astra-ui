//! OHLC Candlestick Chart with Volume Histogram, SMA/VWAP Overlays, and Crosshair Hit-Testing.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

/// Supported chart timeframes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timeframe {
    M1,
    M5,
    M15,
    H1,
    D1,
}

impl Timeframe {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::M1 => "1m",
            Self::M5 => "5m",
            Self::M15 => "15m",
            Self::H1 => "1H",
            Self::D1 => "1D",
        }
    }
}

/// Technical indicator overlays rendered directly over candlesticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartOverlay {
    Sma9,
    Vwap,
}

/// One OHLCV candlestick bar.
#[derive(Debug, Clone, PartialEq)]
pub struct Candle {
    pub ts_label: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

impl Candle {
    #[must_use]
    pub fn new(
        ts_label: impl Into<String>,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: f64,
    ) -> Self {
        Self {
            ts_label: ts_label.into(),
            open,
            high: high.max(open).max(close),
            low: low.min(open).min(close),
            close,
            volume: volume.max(0.0),
        }
    }

    #[must_use]
    pub fn is_bullish(&self) -> bool {
        self.close >= self.open
    }
}

/// Stateful OHLCV candlestick chart model.
#[derive(Debug, Clone)]
pub struct CandlestickChartState {
    pub symbol: String,
    pub timeframe: Timeframe,
    pub candles: Vec<Candle>,
    pub overlays: Vec<ChartOverlay>,
    pub crosshair_index: Option<usize>,
}

impl CandlestickChartState {
    #[must_use]
    pub fn new(symbol: impl Into<String>, timeframe: Timeframe, candles: Vec<Candle>) -> Self {
        Self {
            symbol: symbol.into(),
            timeframe,
            candles,
            overlays: vec![ChartOverlay::Sma9, ChartOverlay::Vwap],
            crosshair_index: None,
        }
    }

    pub fn toggle_overlay(&mut self, overlay: ChartOverlay) {
        if let Some(pos) = self.overlays.iter().position(|o| *o == overlay) {
            self.overlays.remove(pos);
        } else {
            self.overlays.push(overlay);
        }
    }

    #[must_use]
    pub fn last_price(&self) -> Option<f64> {
        self.candles.last().map(|c| c.close)
    }
}

/// Computes Simple Moving Average over `candles.close` for window `period`.
#[must_use]
pub fn compute_sma(candles: &[Candle], period: usize) -> Vec<Option<f64>> {
    let p = period.max(1);
    let mut out = Vec::with_capacity(candles.len());
    let mut sum = 0.0;
    for (i, c) in candles.iter().enumerate() {
        sum += c.close;
        if i >= p {
            sum -= candles[i - p].close;
        }
        if i + 1 >= p {
            out.push(Some(sum / p as f64));
        } else {
            out.push(None);
        }
    }
    out
}

/// Computes cumulative session VWAP (Volume-Weighted Average Price).
#[must_use]
pub fn compute_vwap(candles: &[Candle]) -> Vec<f64> {
    let mut cum_pv = 0.0;
    let mut cum_v = 0.0;
    candles
        .iter()
        .map(|c| {
            let typical = (c.high + c.low + c.close) / 3.0;
            cum_pv += typical * c.volume;
            cum_v += c.volume;
            if cum_v > 1e-9 { cum_pv / cum_v } else { typical }
        })
        .collect()
}

/// Hit-tests pointer `x` inside `rect` to find the nearest candlestick index.
#[must_use]
pub fn hit_test_candle(state: &CandlestickChartState, x: f32, rect: Rect) -> Option<usize> {
    if state.candles.is_empty() {
        return None;
    }
    let pad_l = 12.0;
    let pad_r = 56.0;
    let plot_w = (rect.width - pad_l - pad_r).max(40.0);
    if x < pad_l || x > pad_l + plot_w {
        return None;
    }
    let step = plot_w / state.candles.len() as f32;
    let idx = ((x - pad_l) / step).floor() as usize;
    Some(idx.min(state.candles.len() - 1))
}

/// Paints the OHLC candlestick chart, volume histogram, and enabled overlays onto `ctx`.
pub fn paint_candlestick_chart(
    ctx: &mut DrawCtx<'_>,
    state: &CandlestickChartState,
    _theme: &ThemeTokens,
) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.06, 0.07, 0.10, 1.0), 10.0);

    let pad_l = 12.0;
    let pad_r = 58.0;
    let pad_top = 26.0;
    let pad_bot = 16.0;
    let plot_w = (w - pad_l - pad_r).max(40.0);
    let total_h = (h - pad_top - pad_bot).max(60.0);
    let price_h = total_h * 0.76;
    let vol_h = total_h * 0.20;
    let vol_top = pad_top + price_h + total_h * 0.04;

    let header = match state.crosshair_index.and_then(|i| state.candles.get(i)) {
        Some(c) => format!(
            "{} [{}]  {}  O:{:.2} H:{:.2} L:{:.2} C:{:.2} V:{:.0}",
            state.symbol, state.timeframe.label(), c.ts_label, c.open, c.high, c.low, c.close, c.volume
        ),
        None => format!("{} [{}] — {} bars", state.symbol, state.timeframe.label(), state.candles.len()),
    };
    ctx.text(pad_l, 5.0, w - 20.0, 18.0, header, 11.5, Color::rgba(0.88, 0.91, 0.96, 1.0));

    if state.candles.is_empty() {
        return;
    }

    let min_p = state.candles.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
    let max_p = state.candles.iter().map(|c| c.high).fold(f64::NEG_INFINITY, f64::max);
    let span_p = (max_p - min_p).max(0.01);
    let max_v = state.candles.iter().map(|c| c.volume).fold(0.0_f64, f64::max).max(1.0);
    let y_of = |p: f64| pad_top + ((max_p - p) / span_p) as f32 * price_h;

    // Horizontal price gridlines + right-axis labels.
    let grid_col = Color::rgba(0.20, 0.23, 0.30, 0.55);
    for step in 0..=4 {
        let frac = step as f64 / 4.0;
        let p = max_p - frac * span_p;
        let y = y_of(p);
        ctx.line(pad_l, y, pad_l + plot_w, y, 1.0, grid_col);
        ctx.text(pad_l + plot_w + 4.0, y - 6.0, pad_r - 6.0, 14.0, format!("{p:.2}"), 10.0, Color::rgba(0.62, 0.66, 0.74, 1.0));
    }

    let step_x = plot_w / state.candles.len() as f32;
    let body_w = (step_x * 0.64).clamp(3.0, 18.0);
    let bull = Color::rgba(0.18, 0.80, 0.50, 0.95);
    let bear = Color::rgba(0.92, 0.30, 0.36, 0.95);

    for (i, c) in state.candles.iter().enumerate() {
        let cx = pad_l + (i as f32 + 0.5) * step_x;
        let col = if c.is_bullish() { bull } else { bear };
        ctx.line(cx, y_of(c.high), cx, y_of(c.low), 1.4, col);
        let y_open = y_of(c.open);
        let y_close = y_of(c.close);
        let top = y_open.min(y_close);
        let bh = (y_open - y_close).abs().max(2.0);
        ctx.rounded_rect(cx - body_w * 0.5, top, body_w, bh, 1.5, col);

        // Volume bar.
        let vh = ((c.volume / max_v) as f32 * vol_h).max(1.5);
        let vcol = if c.is_bullish() { Color::rgba(0.18, 0.80, 0.50, 0.35) } else { Color::rgba(0.92, 0.30, 0.36, 0.35) };
        ctx.rounded_rect(cx - body_w * 0.5, vol_top + vol_h - vh, body_w, vh, 1.0, vcol);

        if state.crosshair_index == Some(i) {
            ctx.line(cx, pad_top, cx, vol_top + vol_h, 1.0, Color::rgba(0.96, 0.86, 0.38, 0.75));
        }
    }

    // Overlays: SMA9 & VWAP.
    if state.overlays.contains(&ChartOverlay::Sma9) {
        let sma = compute_sma(&state.candles, 9);
        let col = Color::rgba(0.36, 0.70, 0.98, 0.95);
        for i in 1..sma.len() {
            if let (Some(a), Some(b)) = (sma[i - 1], sma[i]) {
                let x0 = pad_l + (i as f32 - 0.5) * step_x;
                let x1 = pad_l + (i as f32 + 0.5) * step_x;
                ctx.line(x0, y_of(a), x1, y_of(b), 1.6, col);
            }
        }
    }
    if state.overlays.contains(&ChartOverlay::Vwap) {
        let vwap = compute_vwap(&state.candles);
        let col = Color::rgba(0.96, 0.72, 0.24, 0.95);
        for i in 1..vwap.len() {
            let x0 = pad_l + (i as f32 - 0.5) * step_x;
            let x1 = pad_l + (i as f32 + 0.5) * step_x;
            ctx.line(x0, y_of(vwap[i - 1]), x1, y_of(vwap[i]), 1.6, col);
        }
    }
}
