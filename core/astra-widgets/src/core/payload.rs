//! Typed control state payloads replacing ad-hoc `\x1f`-delimited string parsing across
//! measurement, painting, and input dispatch.
//!
//! Provides a single strongly typed [`ControlState`] enum so callers mutate typed fields
//! (`selected_index`, `value`, `min`, `max`, `step`, `open`, `low`, `high`) directly without
//! string allocation or parsing on hot interaction paths.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentedState {
    pub selected_index: usize,
    pub segments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadioGroupState {
    pub selected_index: Option<usize>,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabRowState {
    pub active_index: usize,
    pub tabs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropdownState {
    pub open: bool,
    pub selected_index: Option<usize>,
    pub placeholder: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpinboxState {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

impl SpinboxState {
    #[must_use]
    pub fn format_value(&self) -> String {
        crate::pro_controls::Spinbox::format_value(self.value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragValueState {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub speed: f64,
    pub suffix: String,
}

impl DragValueState {
    #[must_use]
    pub fn display_text(&self) -> String {
        format!("{:.2}{}", self.value, self.suffix)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RangeSliderState {
    /// Normalized lower thumb fraction in `0.0..=1.0`.
    pub low_frac: f32,
    /// Normalized upper thumb fraction in `0.0..=1.0`.
    pub high_frac: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KnobState {
    /// Normalized knob position in `0.0..=1.0`.
    pub normalized: f32,
}

/// Strongly typed runtime state for interactive declarative controls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ControlState {
    Segmented(SegmentedState),
    RadioGroup(RadioGroupState),
    TabRow(TabRowState),
    Dropdown(DropdownState),
    Spinbox(SpinboxState),
    DragValue(DragValueState),
    RangeSlider(RangeSliderState),
    Knob(KnobState),
    Chip { selected: bool },
}

impl ControlState {
    /// Parses a [`ViewNode`](crate::view::ViewNode)'s kind/label into a typed [`ControlState`].
    #[must_use]
    pub fn from_node_parts(kind: &str, label: &str, selected_mod: Option<bool>) -> Option<Self> {
        match kind {
            "SegmentedControl" => {
                let (selected_index, segs) = crate::SegmentedControl::decode_label(label);
                Some(Self::Segmented(SegmentedState {
                    selected_index,
                    segments: segs.into_iter().map(str::to_owned).collect(),
                }))
            }
            "RadioGroup" => {
                let (selected_index, opts) = crate::RadioGroup::decode_label(label);
                Some(Self::RadioGroup(RadioGroupState {
                    selected_index,
                    options: opts.into_iter().map(str::to_owned).collect(),
                }))
            }
            "TabRow" => {
                let (active_index, tabs) = crate::TabRow::decode_label(label);
                Some(Self::TabRow(TabRowState {
                    active_index,
                    tabs: tabs.into_iter().map(str::to_owned).collect(),
                }))
            }
            "DropdownSelect" => {
                let (open, selected_index, placeholder, options) =
                    crate::DropdownSelect::decode_label(label);
                Some(Self::Dropdown(DropdownState {
                    open,
                    selected_index,
                    placeholder: placeholder.to_owned(),
                    options: options.into_iter().map(str::to_owned).collect(),
                }))
            }
            "Spinbox" => {
                let (value, min, max, step) = crate::Spinbox::decode_label(label);
                Some(Self::Spinbox(SpinboxState {
                    value,
                    min,
                    max,
                    step,
                }))
            }
            "DragValue" => {
                let (value, min, max, speed, suffix) = crate::DragValue::decode_label(label);
                Some(Self::DragValue(DragValueState {
                    value,
                    min,
                    max,
                    speed,
                    suffix: suffix.to_owned(),
                }))
            }
            "RangeSlider" => {
                let (low_frac, high_frac) = crate::RangeSlider::decode_fractions(label);
                Some(Self::RangeSlider(RangeSliderState {
                    low_frac,
                    high_frac,
                }))
            }
            "Knob" => {
                let normalized = label.parse::<f32>().unwrap_or(0.5).clamp(0.0, 1.0);
                Some(Self::Knob(KnobState { normalized }))
            }
            "Chip" => Some(Self::Chip {
                selected: selected_mod.unwrap_or(false),
            }),
            _ => None,
        }
    }

    /// Serializes this typed state back into the wire label string consumed by legacy views.
    #[must_use]
    pub fn encode_label(&self) -> Option<String> {
        match self {
            Self::Segmented(s) => (!s.segments.is_empty())
                .then(|| format!("{}\x1f{}", s.selected_index, s.segments.join("\x1f"))),
            Self::RadioGroup(r) => {
                if r.options.is_empty() {
                    None
                } else {
                    let sel = r
                        .selected_index
                        .map_or_else(|| "-".to_owned(), |i| i.to_string());
                    Some(format!("{sel}\x1f{}", r.options.join("\x1f")))
                }
            }
            Self::TabRow(t) => (!t.tabs.is_empty())
                .then(|| format!("{}\x1f{}", t.active_index, t.tabs.join("\x1f"))),
            Self::Dropdown(d) => {
                let open = if d.open { "1" } else { "0" };
                let sel = d
                    .selected_index
                    .map_or_else(|| "-".to_owned(), |i| i.to_string());
                Some(format!(
                    "{open}\x1f{sel}\x1f{}\x1f{}",
                    d.placeholder,
                    d.options.join("\x1f")
                ))
            }
            Self::Spinbox(s) => Some(format!("{}\x1f{}\x1f{}\x1f{}", s.value, s.min, s.max, s.step)),
            Self::DragValue(d) => Some(format!(
                "{}\x1f{}\x1f{}\x1f{}\x1f{}",
                d.value, d.min, d.max, d.speed, d.suffix
            )),
            Self::RangeSlider(r) => Some(format!("{:.4}..{:.4}", r.low_frac, r.high_frac)),
            Self::Knob(k) => Some(format!("{:.4}", k.normalized)),
            Self::Chip { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_state_roundtrips_all_interactive_variants() {
        let cases = vec![
            ("SegmentedControl", "1\x1fA\x1fB\x1fC", None),
            ("RadioGroup", "2\x1fX\x1fY\x1fZ", None),
            ("TabRow", "0\x1fOne\x1fTwo", None),
            ("DropdownSelect", "1\x1f0\x1fPick\x1fLow\x1fHigh", None),
            ("Spinbox", "12\x1f0\x1f20\x1f2", None),
            ("DragValue", "5.5\x1f0\x1f10\x1f0.5\x1fpx", None),
            ("RangeSlider", "0.2000..0.8000", None),
            ("Knob", "0.7500", None),
            ("Chip", "Rust", Some(true)),
        ];
        for (kind, raw, sel) in cases {
            let state = ControlState::from_node_parts(kind, raw, sel).expect("parsed");
            if kind != "Chip" {
                let encoded = state.encode_label().expect("encoded");
                let reparsed = ControlState::from_node_parts(kind, &encoded, sel).expect("reparsed");
                assert_eq!(state, reparsed, "roundtrip mismatch for {kind}");
            } else {
                assert_eq!(state, ControlState::Chip { selected: true });
            }
        }
    }
}
