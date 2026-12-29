//! KiCad-style Multi-Layer PCB Layout Canvas, Copper Stackup, and Ratsnest Airwires.

use crate::ui::{container, vstack};
use crate::ui_widgets::cad_pcb::bezier::CadPoint;
use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Standard PCB fabrication layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CopperLayer {
    TopCopper,
    InnerGnd,
    InnerPwr,
    BottomCopper,
    Silkscreen,
}

impl CopperLayer {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TopCopper => "F.Cu (Top)",
            Self::InnerGnd => "In1.Cu (GND)",
            Self::InnerPwr => "In2.Cu (PWR)",
            Self::BottomCopper => "B.Cu (Bottom)",
            Self::Silkscreen => "F.Silkscreen",
        }
    }

    #[must_use]
    pub const fn color(self) -> Color {
        match self {
            Self::TopCopper => Color::rgba(0.90, 0.28, 0.30, 0.92),
            Self::InnerGnd => Color::rgba(0.24, 0.76, 0.44, 0.85),
            Self::InnerPwr => Color::rgba(0.88, 0.66, 0.20, 0.85),
            Self::BottomCopper => Color::rgba(0.26, 0.56, 0.94, 0.92),
            Self::Silkscreen => Color::rgba(0.90, 0.92, 0.96, 0.85),
        }
    }
}

/// Through-hole or SMD PCB pad connected to a logical net.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbPad {
    pub id: u64,
    pub net: String,
    pub pos: CadPoint,
    pub radius: f32,
    pub layer: CopperLayer,
}

/// Routed copper trace polyline on a specific PCB layer.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbTrace {
    pub net: String,
    pub layer: CopperLayer,
    pub width: f32,
    pub points: Vec<CadPoint>,
}

/// Stateful PCB board layout model.
#[derive(Debug, Clone)]
pub struct PcbBoardState {
    pub board_name: String,
    pub width_mm: f32,
    pub height_mm: f32,
    pub pads: Vec<PcbPad>,
    pub traces: Vec<PcbTrace>,
    pub visible_layers: Vec<CopperLayer>,
    pub show_ratsnest: bool,
}

impl PcbBoardState {
    #[must_use]
    pub fn new(board_name: impl Into<String>, width_mm: f32, height_mm: f32) -> Self {
        Self {
            board_name: board_name.into(),
            width_mm,
            height_mm,
            pads: Vec::new(),
            traces: Vec::new(),
            visible_layers: vec![
                CopperLayer::TopCopper,
                CopperLayer::InnerGnd,
                CopperLayer::BottomCopper,
                CopperLayer::Silkscreen,
            ],
            show_ratsnest: true,
        }
    }

    pub fn toggle_layer(&mut self, layer: CopperLayer) {
        if let Some(pos) = self.visible_layers.iter().position(|l| *l == layer) {
            self.visible_layers.remove(pos);
        } else {
            self.visible_layers.push(layer);
        }
    }

    /// Returns unrouted `(pad_a, pad_b)` ratsnest airwire pairs sharing a net without a routed trace.
    #[must_use]
    pub fn unrouted_ratsnest_pairs(&self) -> Vec<(&PcbPad, &PcbPad)> {
        let mut pairs = Vec::new();
        for (i, a) in self.pads.iter().enumerate() {
            let routed = self.traces.iter().any(|t| t.net == a.net);
            if routed {
                continue;
            }
            if let Some(b) = self.pads.iter().skip(i + 1).find(|p| p.net == a.net) {
                pairs.push((a, b));
            }
        }
        pairs
    }
}

/// Paints the PCB board outline, routed copper traces, drill pads, and ratsnest airwires.
pub fn paint_pcb_layout(ctx: &mut DrawCtx<'_>, state: &PcbBoardState, _theme: &ThemeTokens) {
    let w = ctx.rect.width;
    let h = ctx.rect.height;
    ctx.clear(Color::rgba(0.05, 0.06, 0.08, 1.0), 8.0);

    // Solder-mask board substrate.
    ctx.rounded_rect(18.0, 22.0, (w - 36.0).max(80.0), (h - 36.0).max(80.0), 8.0, Color::rgba(0.07, 0.16, 0.12, 1.0));
    ctx.text(26.0, 6.0, w - 40.0, 14.0, format!("{} ({:.0}x{:.0} mm)", state.board_name, state.width_mm, state.height_mm), 10.5, Color::rgba(0.84, 0.88, 0.94, 1.0));

    // Routed copper traces per visible layer.
    for trace in &state.traces {
        if !state.visible_layers.contains(&trace.layer) {
            continue;
        }
        let col = trace.layer.color();
        for pair in trace.points.windows(2) {
            ctx.line(pair[0].x, pair[0].y, pair[1].x, pair[1].y, trace.width.max(2.0), col);
        }
    }

    // Pads & drill holes.
    let gold = Color::rgba(0.92, 0.78, 0.34, 0.98);
    let drill = Color::rgba(0.04, 0.05, 0.07, 1.0);
    for pad in &state.pads {
        if !state.visible_layers.contains(&pad.layer) {
            continue;
        }
        ctx.circle(pad.pos.x, pad.pos.y, pad.radius, gold);
        ctx.circle(pad.pos.x, pad.pos.y, (pad.radius * 0.45).max(2.0), drill);
        ctx.text(pad.pos.x + pad.radius + 3.0, pad.pos.y - 6.0, 54.0, 12.0, &pad.net, 9.0, Color::rgba(0.88, 0.92, 0.96, 0.85));
    }

    // Ratsnest airwires.
    if state.show_ratsnest {
        let air = Color::rgba(0.94, 0.96, 1.0, 0.65);
        for (a, b) in state.unrouted_ratsnest_pairs() {
            ctx.line(a.pos.x, a.pos.y, b.pos.x, b.pos.y, 1.0, air);
        }
    }
}

/// Renders the PCB layer stackup and ratsnest summary panel.
#[must_use]
pub fn pcb_layer_stackup_view(state: &PcbBoardState, theme: &ThemeTokens) -> impl View {
    let all = [
        CopperLayer::TopCopper,
        CopperLayer::InnerGnd,
        CopperLayer::InnerPwr,
        CopperLayer::BottomCopper,
        CopperLayer::Silkscreen,
    ];
    let mut col = vstack(5.0)
        .push(Text::new("Layer Stackup").font_size(13.0))
        .push(Text::new(format!(
            "Traces: {}  •  Unrouted Airwires: {}",
            state.traces.len(),
            state.unrouted_ratsnest_pairs().len()
        )).font_size(11.0));

    for layer in all {
        let vis = state.visible_layers.contains(&layer);
        let mark = if vis { "●" } else { "○" };
        let bg = if vis { layer.color() } else { theme.background };
        col = col.push(
            container(Text::new(format!("{mark} {}", layer.label())).font_size(11.0))
                .pad(5.0)
                .rounded(4.0)
                .background(bg),
        );
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
