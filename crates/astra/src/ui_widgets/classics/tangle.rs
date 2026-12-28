//! Bret Victor's **Tangle**-inspired Reactive Explorable Documents.
//!
//! Embeds scrubbable adjustable numbers and live computed readouts directly inside
//! natural prose (`"At [20 m/s] and [45 deg], range is [40.8 m]"`), turning static
//! explanations into interactive math, physics, finance, and science articles.

use crate::ui::{button, container, hstack, text};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, HStack, ViewExt};
use std::collections::BTreeMap;

/// An inline scrubbable numeric variable inside a [`TangleModel`].
#[derive(Debug, Clone, PartialEq)]
pub struct TangleVar {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub unit: String,
    pub precision: usize,
}

impl TangleVar {
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        value: f64,
        min: f64,
        max: f64,
        step: f64,
        unit: impl Into<String>,
        precision: usize,
    ) -> Self {
        let lo = min.min(max);
        let hi = min.max(max);
        Self {
            name: name.into(),
            value: value.clamp(lo, hi),
            min: lo,
            max: hi,
            step: step.abs().max(1e-6),
            unit: unit.into(),
            precision,
        }
    }

    /// Scrubs the variable by horizontal pointer drag `delta_px` (quantized to `step`).
    pub fn scrub(&mut self, delta_px: f32, px_per_step: f32) {
        let scale = px_per_step.max(1.0);
        let steps = (f64::from(delta_px) / f64::from(scale)).round();
        self.set(self.value + steps * self.step);
    }

    /// Sets and clamps the variable to `[min, max]`.
    pub fn set(&mut self, next: f64) {
        if next.is_finite() {
            self.value = next.clamp(self.min, self.max);
        }
    }

    /// Formats the variable value with precision and optional unit suffix.
    #[must_use]
    pub fn format_value(&self) -> String {
        if self.unit.is_empty() {
            format!("{:.*}", self.precision, self.value)
        } else {
            format!("{:.*} {}", self.precision, self.value, self.unit)
        }
    }
}

/// Read-only snapshot of variable values passed to computed Tangle formulas.
pub struct TangleValues<'a> {
    vars: &'a BTreeMap<String, TangleVar>,
    computed: &'a BTreeMap<String, f64>,
}

impl<'a> TangleValues<'a> {
    #[must_use]
    pub fn get(&self, name: &str) -> f64 {
        if let Some(v) = self.vars.get(name) {
            v.value
        } else {
            self.computed.get(name).copied().unwrap_or(0.0)
        }
    }
}

type TangleFormula = Box<dyn Fn(&TangleValues<'_>) -> f64>;

/// Reactive state container pairing scrubbable inputs with derived formulas.
#[derive(Default)]
pub struct TangleModel {
    vars: BTreeMap<String, TangleVar>,
    formulas: Vec<(String, TangleFormula)>,
    computed: BTreeMap<String, f64>,
}

impl TangleModel {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an adjustable input variable and recomputes derived outputs.
    #[must_use]
    pub fn with_var(mut self, var: TangleVar) -> Self {
        self.vars.insert(var.name.clone(), var);
        self.recompute();
        self
    }

    /// Registers a derived formula evaluated in registration order.
    #[must_use]
    pub fn with_computed(
        mut self,
        name: impl Into<String>,
        formula: impl Fn(&TangleValues<'_>) -> f64 + 'static,
    ) -> Self {
        self.formulas.push((name.into(), Box::new(formula)));
        self.recompute();
        self
    }

    /// Sets an input variable by name and recomputes all derived formulas.
    pub fn set(&mut self, name: &str, value: f64) {
        if let Some(v) = self.vars.get_mut(name) {
            v.set(value);
            self.recompute();
        }
    }

    /// Scrubs an input variable horizontally by `delta_px` and recomputes derived outputs.
    pub fn scrub(&mut self, name: &str, delta_px: f32, px_per_step: f32) {
        if let Some(v) = self.vars.get_mut(name) {
            v.scrub(delta_px, px_per_step);
            self.recompute();
        }
    }

    /// Increments or decrements an input variable by `steps * var.step`.
    pub fn nudge(&mut self, name: &str, steps: f64) {
        if let Some(v) = self.vars.get_mut(name) {
            let next = v.value + steps * v.step;
            v.set(next);
            self.recompute();
        }
    }

    /// Returns the current value of either an input variable or a computed readout.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<f64> {
        if let Some(v) = self.vars.get(name) {
            Some(v.value)
        } else {
            self.computed.get(name).copied()
        }
    }

    #[must_use]
    pub fn var(&self, name: &str) -> Option<&TangleVar> {
        self.vars.get(name)
    }

    fn recompute(&mut self) {
        self.computed.clear();
        for (name, formula) in &self.formulas {
            let val = {
                let view = TangleValues {
                    vars: &self.vars,
                    computed: &self.computed,
                };
                formula(&view)
            };
            self.computed.insert(name.clone(), val);
        }
    }
}

/// One inline token inside a [`TangleDoc`] explorable sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TangleSegment {
    Text(String),
    Adjustable { var: String },
    Computed { name: String, unit: String, precision: usize },
}

/// Composable explorable sentence combining prose, scrubbable variables, and live readouts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TangleDoc {
    pub segments: Vec<TangleSegment>,
}

impl TangleDoc {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn text(mut self, s: impl Into<String>) -> Self {
        self.segments.push(TangleSegment::Text(s.into()));
        self
    }

    #[must_use]
    pub fn adjustable(mut self, var: impl Into<String>) -> Self {
        self.segments.push(TangleSegment::Adjustable { var: var.into() });
        self
    }

    #[must_use]
    pub fn computed(
        mut self,
        name: impl Into<String>,
        unit: impl Into<String>,
        precision: usize,
    ) -> Self {
        self.segments.push(TangleSegment::Computed {
            name: name.into(),
            unit: unit.into(),
            precision,
        });
        self
    }

    /// Renders the live evaluated prose string (useful for copy-paste, export, or a11y).
    #[must_use]
    pub fn render_plain(&self, model: &TangleModel) -> String {
        let mut out = String::new();
        for seg in &self.segments {
            match seg {
                TangleSegment::Text(t) => out.push_str(t),
                TangleSegment::Adjustable { var } => {
                    if let Some(v) = model.var(var) {
                        out.push_str(&v.format_value());
                    }
                }
                TangleSegment::Computed {
                    name,
                    unit,
                    precision,
                } => {
                    let val = model.get(name).unwrap_or(0.0);
                    if unit.is_empty() {
                        out.push_str(&format!("{val:.precision$}"));
                    } else {
                        out.push_str(&format!("{val:.precision$} {unit}"));
                    }
                }
            }
        }
        out
    }

    /// Builds an interactive inline Astra [`HStack`] where adjustable tokens have live
    /// `-` / `+` step controls and computed outputs display as highlighted readouts.
    #[must_use]
    pub fn render_inline(
        &self,
        model: &TangleModel,
        theme: &ThemeTokens,
        on_nudge: impl Fn(String, f64) + Clone + 'static,
    ) -> HStack {
        let mut row = hstack(4.0);
        for seg in &self.segments {
            match seg {
                TangleSegment::Text(t) => {
                    row = row.push(text(t.clone()).font_size(14.0));
                }
                TangleSegment::Adjustable { var } => {
                    let display = model
                        .var(var)
                        .map_or_else(|| var.clone(), TangleVar::format_value);
                    let cb_dec = on_nudge.clone();
                    let cb_inc = on_nudge.clone();
                    let v_dec = var.clone();
                    let v_inc = var.clone();

                    let pill = hstack(2.0)
                        .push(
                            button("-")
                                .style(ButtonStyle::Secondary)
                                .on_click(move || cb_dec(v_dec.clone(), -1.0)),
                        )
                        .push(
                            container(text(display).font_size(14.0))
                                .background(theme.accent)
                                .rounded(4.0)
                                .pad(4.0),
                        )
                        .push(
                            button("+")
                                .style(ButtonStyle::Secondary)
                                .on_click(move || cb_inc(v_inc.clone(), 1.0)),
                        );
                    row = row.push(pill);
                }
                TangleSegment::Computed {
                    name,
                    unit,
                    precision,
                } => {
                    let val = model.get(name).unwrap_or(0.0);
                    let formatted = if unit.is_empty() {
                        format!("{val:.precision$}")
                    } else {
                        format!("{val:.precision$} {unit}")
                    };
                    row = row.push(
                        container(text(formatted).font_size(14.0))
                            .background(theme.surface)
                            .rounded(4.0)
                            .pad(4.0),
                    );
                }
            }
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::View;

    #[test]
    fn tangle_model_recomputes_projectile_range_on_scrub() {
        let mut model = TangleModel::new()
            .with_var(TangleVar::new("v0", 20.0, 1.0, 100.0, 1.0, "m/s", 0))
            .with_var(TangleVar::new("deg", 45.0, 5.0, 85.0, 5.0, "deg", 0))
            .with_computed("range", |v| {
                let v0 = v.get("v0");
                let rad = v.get("deg").to_radians();
                (v0 * v0 * (2.0 * rad).sin()) / 9.81
            });

        let r0 = model.get("range").unwrap();
        assert!((r0 - 40.7747).abs() < 1e-2);

        // Scrub v0 right by 40px at 8px/step => +5 m/s -> 25 m/s
        model.scrub("v0", 40.0, 8.0);
        assert_eq!(model.get("v0"), Some(25.0));
        let r1 = model.get("range").unwrap();
        assert!((r1 - (625.0 / 9.81)).abs() < 1e-2);

        let doc = TangleDoc::new()
            .text("At ")
            .adjustable("v0")
            .text(" and ")
            .adjustable("deg")
            .text(", range is ")
            .computed("range", "m", 1)
            .text(".");
        assert_eq!(doc.render_plain(&model), "At 25 m/s and 45 deg, range is 63.7 m.");

        let view = doc.render_inline(&model, &ThemeTokens::dark(), |_, _| {});
        let mut next_id = 1_u64;
        let node = view.into_node(&mut next_id);
        assert_eq!(node.children.len(), 7);
    }
}
