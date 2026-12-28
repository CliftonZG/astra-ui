//! Quartz Composer / Pure Data-inspired **Typed Reactive Patchbay (`PatchGraph`)**.
//!
//! Wires external parameters, LFOs, math/DSP operators, and 1-pole smoothers as a
//! compact declarative node-and-edge graph with topological evaluation, cycle
//! detection, and built-in live node/wire canvas rendering.

use crate::ui_widgets::draw_ctx::DrawCtx;
use astra_style_layout::{Color, ThemeTokens};
use std::collections::{BTreeMap, VecDeque};

/// Handle to a node inside a [`PatchGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PatchNodeId(pub usize);

/// Signal operator executed by a node in a [`PatchGraph`].
#[derive(Debug, Clone, PartialEq)]
pub enum PatchOp {
    /// Constant scalar value.
    Const(f32),
    /// Named external parameter fed from UI sliders, MIDI, or sensors.
    Param(String),
    /// Elapsed simulation time in seconds.
    Time,
    /// Sine low-frequency oscillator outputting `[-1.0, 1.0]`.
    Lfo { freq_hz: f32, phase_offset: f32 },
    /// `in[0] + in[1]`
    Add,
    /// `in[0] - in[1]`
    Sub,
    /// `in[0] * in[1]`
    Mul,
    /// Safe division `in[0] / in[1]` (returns `0.0` when `|in[1]| < 1e-6`).
    Div,
    /// `sin(in[0])`
    Sin,
    /// `cos(in[0])`
    Cos,
    /// `|in[0]|`
    Abs,
    /// Clamps `in[0]` to `[min, max]`.
    Clamp { min: f32, max: f32 },
    /// Linearly remaps `in[0]` from `[in_min, in_max]` to `[out_min, out_max]`.
    MapRange {
        in_min: f32,
        in_max: f32,
        out_min: f32,
        out_max: f32,
    },
    /// 1-pole exponential smoother (`alpha` in `(0, 1]`).
    Smooth { alpha: f32 },
    /// Linear interpolation `in[0] + (in[1] - in[0]) * clamp(in[2], 0, 1)`.
    Mix,
    /// Outputs `1.0` if `in[0] > in[1]`, else `0.0`.
    CompareGt,
}

/// Directed wire from `from` node's output into `to` node's `input_slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatchWire {
    pub from: PatchNodeId,
    pub to: PatchNodeId,
    pub input_slot: usize,
}

/// Error returned when evaluating an invalid [`PatchGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    CycleDetected,
}

#[derive(Debug, Clone, PartialEq)]
struct PatchNode {
    name: String,
    op: PatchOp,
    value: f32,
    state: f32,
}

/// Declarative reactive dataflow graph for synths, shaders, and physics controls.
#[derive(Debug, Clone, Default)]
pub struct PatchGraph {
    nodes: Vec<PatchNode>,
    wires: Vec<PatchWire>,
    params: BTreeMap<String, f32>,
    time_secs: f32,
}

impl PatchGraph {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a node to the patchbay and returns its [`PatchNodeId`].
    pub fn add_node(&mut self, name: impl Into<String>, op: PatchOp) -> PatchNodeId {
        let id = PatchNodeId(self.nodes.len());
        self.nodes.push(PatchNode {
            name: name.into(),
            op,
            value: 0.0,
            state: 0.0,
        });
        id
    }

    /// Connects `from`'s output into `to`'s `input_slot` (replacing any prior wire on that slot).
    pub fn connect(&mut self, from: PatchNodeId, to: PatchNodeId, input_slot: usize) {
        self.wires
            .retain(|w| !(w.to == to && w.input_slot == input_slot));
        self.wires.push(PatchWire {
            from,
            to,
            input_slot,
        });
    }

    /// Updates a named external parameter (read by [`PatchOp::Param`]).
    pub fn set_param(&mut self, name: impl Into<String>, value: f32) {
        self.params.insert(name.into(), value);
    }

    /// Returns the most recently evaluated output of `id`.
    #[must_use]
    pub fn value(&self, id: PatchNodeId) -> f32 {
        self.nodes.get(id.0).map_or(0.0, |n| n.value)
    }

    /// Evaluates the entire patchbay in topological order after advancing time by `dt_secs`.
    pub fn evaluate(&mut self, dt_secs: f32) -> Result<(), PatchError> {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.time_secs += dt_secs;
        }

        let n = self.nodes.len();
        let mut in_degree = vec![0_usize; n];
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];

        for w in &self.wires {
            if w.from.0 < n && w.to.0 < n {
                adj[w.from.0].push(w.to.0);
                in_degree[w.to.0] += 1;
            }
        }

        let mut queue: VecDeque<usize> = (0..n).filter(|&i| in_degree[i] == 0).collect();
        let mut order = Vec::with_capacity(n);

        while let Some(u) = queue.pop_front() {
            order.push(u);
            for &v in &adj[u] {
                in_degree[v] -= 1;
                if in_degree[v] == 0 {
                    queue.push_back(v);
                }
            }
        }

        if order.len() != n {
            return Err(PatchError::CycleDetected);
        }

        for idx in order {
            let mut inputs = [0.0_f32; 3];
            for w in &self.wires {
                if w.to.0 == idx && w.input_slot < 3 && w.from.0 < n {
                    inputs[w.input_slot] = self.nodes[w.from.0].value;
                }
            }

            let t = self.time_secs;
            let node = &mut self.nodes[idx];
            let out = match &node.op {
                PatchOp::Const(v) => *v,
                PatchOp::Param(name) => self.params.get(name).copied().unwrap_or(0.0),
                PatchOp::Time => t,
                PatchOp::Lfo {
                    freq_hz,
                    phase_offset,
                } => (std::f32::consts::TAU * freq_hz * t + phase_offset).sin(),
                PatchOp::Add => inputs[0] + inputs[1],
                PatchOp::Sub => inputs[0] - inputs[1],
                PatchOp::Mul => inputs[0] * inputs[1],
                PatchOp::Div => {
                    if inputs[1].abs() < 1e-6 {
                        0.0
                    } else {
                        inputs[0] / inputs[1]
                    }
                }
                PatchOp::Sin => inputs[0].sin(),
                PatchOp::Cos => inputs[0].cos(),
                PatchOp::Abs => inputs[0].abs(),
                PatchOp::Clamp { min, max } => inputs[0].clamp(*min, *max),
                PatchOp::MapRange {
                    in_min,
                    in_max,
                    out_min,
                    out_max,
                } => {
                    let span = (in_max - in_min).abs().max(1e-6);
                    let u = (inputs[0] - in_min) / span;
                    out_min + (out_max - out_min) * u
                }
                PatchOp::Smooth { alpha } => {
                    let a = alpha.clamp(0.001, 1.0);
                    node.state += (inputs[0] - node.state) * a;
                    node.state
                }
                PatchOp::Mix => {
                    let u = inputs[2].clamp(0.0, 1.0);
                    inputs[0] + (inputs[1] - inputs[0]) * u
                }
                PatchOp::CompareGt => {
                    if inputs[0] > inputs[1] {
                        1.0
                    } else {
                        0.0
                    }
                }
            };
            node.value = out;
        }

        Ok(())
    }

    /// Renders a live node-and-wire preview of the patchbay onto `ctx`.
    pub fn render_preview(&self, ctx: &mut DrawCtx<'_>, theme: &ThemeTokens) {
        ctx.clear(theme.background, 8.0);
        if self.nodes.is_empty() {
            return;
        }
        let cols = 3_usize;
        let box_w = 112.0_f32;
        let box_h = 44.0_f32;
        let gap_x = 28.0_f32;
        let gap_y = 22.0_f32;

        let pos = |i: usize| -> (f32, f32) {
            let col = i % cols;
            let row = i / cols;
            (16.0 + col as f32 * (box_w + gap_x), 16.0 + row as f32 * (box_h + gap_y))
        };

        for w in &self.wires {
            let (x0, y0) = pos(w.from.0);
            let (x1, y1) = pos(w.to.0);
            ctx.arrow(
                x0 + box_w,
                y0 + box_h * 0.5,
                x1,
                y1 + box_h * 0.5,
                1.5,
                theme.accent,
            );
        }

        for (i, node) in self.nodes.iter().enumerate() {
            let (x, y) = pos(i);
            ctx.rounded_rect(x, y, box_w, box_h, 6.0, theme.surface);
            ctx.text(
                x + 6.0,
                y + 4.0,
                box_w - 12.0,
                16.0,
                node.name.clone(),
                11.0,
                theme.foreground,
            );
            ctx.text(
                x + 6.0,
                y + 22.0,
                box_w - 12.0,
                16.0,
                format!("{:.3}", node.value),
                11.0,
                Color::rgba(0.55, 0.85, 0.98, 1.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{DisplayList, Rect};

    #[test]
    fn patch_graph_evaluates_lfo_map_and_param_chain() {
        let mut g = PatchGraph::new();
        let lfo = g.add_node("LFO", PatchOp::Lfo { freq_hz: 1.0, phase_offset: 0.0 });
        let map = g.add_node(
            "FreqMap",
            PatchOp::MapRange {
                in_min: -1.0,
                in_max: 1.0,
                out_min: 220.0,
                out_max: 440.0,
            },
        );
        let gain = g.add_node("Gain", PatchOp::Param("gain".into()));
        let out = g.add_node("Out", PatchOp::Mul);

        g.connect(lfo, map, 0);
        g.connect(map, out, 0);
        g.connect(gain, out, 1);
        g.set_param("gain", 0.5);

        // At t = 0.25s, sin(2*pi*1*0.25) = 1.0 -> mapped to 440.0 -> * 0.5 = 220.0
        g.evaluate(0.25).unwrap();
        assert!((g.value(lfo) - 1.0).abs() < 1e-4);
        assert!((g.value(map) - 440.0).abs() < 1e-3);
        assert!((g.value(out) - 220.0).abs() < 1e-3);

        let mut dl = DisplayList::new();
        let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 460.0, 200.0), &mut dl, None);
        g.render_preview(&mut ctx, &ThemeTokens::dark());
        assert!(!dl.is_empty());
    }

    #[test]
    fn patch_graph_detects_cycles() {
        let mut g = PatchGraph::new();
        let a = g.add_node("A", PatchOp::Add);
        let b = g.add_node("B", PatchOp::Add);
        g.connect(a, b, 0);
        g.connect(b, a, 0);
        assert_eq!(g.evaluate(0.016), Err(PatchError::CycleDetected));
    }
}
