//! Ultra-compact layout & widget DSL functions designed to minimize tokens when
//! humans or AI agents author Astra UI trees.

use super::ui::{button, text, text_field, hstack, vstack};
use astra_widgets::{HStack, VStack, View, ViewExt};

/// Compact vertical stack shorthand (`col(8.0)`).
#[must_use]
pub fn col(gap: f32) -> VStack {
    vstack(gap)
}

/// Compact horizontal stack shorthand (`row(8.0)`).
#[must_use]
pub fn row(gap: f32) -> HStack {
    hstack(gap)
}

/// Compact text label shorthand.
#[must_use]
pub fn lbl(s: impl Into<String>) -> impl View {
    text(s)
}

/// Compact action button shorthand (`btn("Save", "save_id")`).
#[must_use]
pub fn btn(label: impl Into<String>, action_id: impl Into<String>) -> impl View {
    button(label).on_click_id(action_id)
}

/// Compact text input shorthand.
#[must_use]
pub fn inp(placeholder: impl Into<String>) -> impl View {
    text_field(placeholder)
}

/// Compact key-value readout row (e.g., `kv("Latency", "4.2 ms")`).
#[must_use]
pub fn kv(key: impl Into<String>, value: impl Into<String>) -> impl View {
    hstack(8.0).push(text(key)).push(text(value))
}

/// Compact KPI readout block (label, big value, delta).
#[must_use]
pub fn kpi(
    label: impl Into<String>,
    value: impl Into<String>,
    delta: impl Into<String>,
) -> impl View {
    vstack(2.0)
        .push(text(label).text_size(12.0))
        .push(text(value).text_size(24.0))
        .push(text(delta).text_size(12.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsl_builders_produce_valid_nodes() {
        let mut next = 1u64;
        let view = col(8.0)
            .push(lbl("Dashboard"))
            .push(row(6.0).push(btn("Run", "run")).push(inp("Filter")))
            .push(kv("FPS", "120"))
            .push(kpi("Users", "14.2K", "+8%"));
        let node = view.into_node(&mut next);
        assert_eq!(node.children.len(), 4);
    }
}
