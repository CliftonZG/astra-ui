//! Material 3 / Compose-style form controls and interactive indicators.

use crate::view::{View, ViewId, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

fn leaf_node(
    next_id: &mut u64,
    kind: &str,
    label: Option<String>,
    modifiers: ViewModifier,
) -> ViewNode {
    let id = ViewId(*next_id);
    *next_id += 1;
    ViewNode {
        id,
        kind: kind.into(),
        label: label.map(Into::into),
        spacing: 0.0,
        modifiers,
        children: Vec::new(),
    }
}

/// Propagates a control's `enabled` struct field into `modifiers.enabled` so the runtime's
/// unified activation gate sees it. Leaves an already-declared `.enabled(..)` modifier intact
/// and keeps the enabled default as `None` for zero-work repeat frames.
fn with_enabled(mut modifiers: ViewModifier, enabled: bool) -> ViewModifier {
    if !enabled && modifiers.enabled.is_none() {
        modifiers.enabled = Some(false);
    }
    modifiers
}

/// On/off toggle switch with optional label and disabled state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Switch {
    pub on: bool,
    pub label: Option<String>,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl Switch {
    #[must_use]
    pub fn new(on: bool) -> Self {
        Self {
            on,
            label: None,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Toggles the switch if enabled, returning the resulting state.
    pub fn toggle(&mut self) -> bool {
        if self.enabled {
            self.on = !self.on;
        }
        self.on
    }
}

impl View for Switch {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = match self.label {
            Some(text) => format!("{text}:{}", self.on),
            None => self.on.to_string(),
        };
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(next_id, "Switch", Some(label), modifiers)
    }
}

/// Checkbox supporting checked, unchecked, and indeterminate states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Checkbox {
    pub label: String,
    pub checked: bool,
    pub indeterminate: bool,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl Checkbox {
    #[must_use]
    pub fn new(label: impl Into<String>, checked: bool) -> Self {
        Self {
            label: label.into(),
            checked,
            indeterminate: false,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Toggles between unchecked and checked, clearing any indeterminate state.
    pub fn toggle(&mut self) -> bool {
        if self.enabled {
            self.indeterminate = false;
            self.checked = !self.checked;
        }
        self.checked
    }
}

impl View for Checkbox {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let state = if self.indeterminate {
            "indeterminate"
        } else if self.checked {
            "true"
        } else {
            "false"
        };
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(
            next_id,
            "Checkbox",
            Some(format!("{}:{state}", self.label)),
            modifiers,
        )
    }
}

/// Mutually exclusive radio button group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadioGroup {
    pub options: Vec<String>,
    pub selected_index: Option<usize>,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl RadioGroup {
    #[must_use]
    pub fn new(options: Vec<String>, selected_index: Option<usize>) -> Self {
        let valid = selected_index.filter(|&i| i < options.len());
        Self {
            options,
            selected_index: valid,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    /// Selects an option by index if enabled and in bounds.
    pub fn select(&mut self, index: usize) -> bool {
        if self.enabled && index < self.options.len() {
            self.selected_index = Some(index);
            true
        } else {
            false
        }
    }
    #[must_use]
    pub fn selected_label(&self) -> Option<&str> {
        self.selected_index
            .and_then(|i| self.options.get(i).map(String::as_str))
    }
}

impl RadioGroup {
    /// Decodes `(selected_index, options)` encoded into [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (Option<usize>, Vec<&str>) {
        let mut parts = raw.split('\x1f');
        if let Some(first) = parts.next() {
            let parsed = if first == "-" {
                Some(None)
            } else {
                first.parse::<usize>().ok().map(Some)
            };
            if let Some(idx_opt) = parsed {
                let opts: Vec<&str> = parts.collect();
                if !opts.is_empty() {
                    return (idx_opt.filter(|&i| i < opts.len()), opts);
                }
            }
        }
        if raw.is_empty() {
            (None, Vec::new())
        } else {
            (Some(0), vec![raw])
        }
    }
}

impl View for RadioGroup {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = if self.options.is_empty() {
            None
        } else {
            let sel = self
                .selected_index
                .map_or_else(|| "-".to_owned(), |i| i.to_string());
            Some(format!("{sel}\x1f{}", self.options.join("\x1f")))
        };
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(next_id, "RadioGroup", label, modifiers)
    }
}

/// Range slider supporting both continuous values and discrete snapped steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slider {
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub steps: Option<u32>,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl Slider {
    #[must_use]
    pub fn new(value: f32, min: f32, max: f32) -> Self {
        let (lo, hi) = if min <= max { (min, max) } else { (max, min) };
        Self {
            value: value.clamp(lo, hi),
            min: lo,
            max: hi,
            steps: None,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    /// Configures discrete step intervals between `min` and `max`.
    #[must_use]
    pub fn steps(mut self, steps: u32) -> Self {
        self.steps = (steps > 0).then_some(steps);
        self.value = self.clamp_and_snap(self.value);
        self
    }
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    /// Updates the slider value, clamping to `[min, max]` and snapping to steps if configured.
    pub fn set_value(&mut self, value: f32) -> f32 {
        if self.enabled {
            self.value = self.clamp_and_snap(value);
        }
        self.value
    }
    /// Returns the normalized value in `[0.0, 1.0]`.
    #[must_use]
    pub fn normalized(&self) -> f32 {
        let span = self.max - self.min;
        if span <= f32::EPSILON {
            0.0
        } else {
            ((self.value - self.min) / span).clamp(0.0, 1.0)
        }
    }
    fn clamp_and_snap(&self, raw: f32) -> f32 {
        let clamped = raw.clamp(self.min, self.max);
        let Some(steps) = self.steps else {
            return clamped;
        };
        let span = self.max - self.min;
        if span <= f32::EPSILON {
            return self.min;
        }
        let step_size = span / steps as f32;
        (self.min + ((clamped - self.min) / step_size).round() * step_size)
            .clamp(self.min, self.max)
    }
}

impl View for Slider {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(
            next_id,
            "Slider",
            Some(format!("{:.2}", self.value.clamp(self.min, self.max))),
            modifiers,
        )
    }
}

/// Linear progress indicator supporting determinate (`Some`) and indeterminate (`None`) modes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressBar {
    pub progress: Option<f32>,
    pub label: Option<String>,
    pub modifiers: ViewModifier,
}

impl ProgressBar {
    #[must_use]
    pub fn new(progress: f32) -> Self {
        Self {
            progress: Some(progress.clamp(0.0, 1.0)),
            label: None,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn indeterminate() -> Self {
        Self {
            progress: None,
            label: None,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
    pub fn set_progress(&mut self, progress: f32) {
        self.progress = Some(progress.clamp(0.0, 1.0));
    }
    #[must_use]
    pub fn is_indeterminate(&self) -> bool {
        self.progress.is_none()
    }
}

impl View for ProgressBar {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = self.progress.map_or_else(
            || "indeterminate".into(),
            |p| format!("{:.2}", p.clamp(0.0, 1.0)),
        );
        leaf_node(next_id, "ProgressBar", Some(label), self.modifiers)
    }
}

/// Circular progress spinner supporting determinate and indeterminate modes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CircularProgress {
    pub progress: Option<f32>,
    pub size_px: f32,
    pub stroke_width: f32,
    pub modifiers: ViewModifier,
}

impl CircularProgress {
    #[must_use]
    pub fn new(progress: f32) -> Self {
        Self {
            progress: Some(progress.clamp(0.0, 1.0)),
            size_px: 36.0,
            stroke_width: 4.0,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn indeterminate() -> Self {
        Self {
            progress: None,
            size_px: 36.0,
            stroke_width: 4.0,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn size(mut self, size_px: f32) -> Self {
        self.size_px = size_px.max(1.0);
        self
    }
    #[must_use]
    pub fn stroke_width(mut self, stroke_width: f32) -> Self {
        self.stroke_width = stroke_width.max(1.0);
        self
    }
}

impl View for CircularProgress {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = self.progress.map_or_else(
            || "indeterminate".into(),
            |p| format!("{:.2}", p.clamp(0.0, 1.0)),
        );
        let mut modifiers = self.modifiers;
        if modifiers.width.is_none() {
            modifiers.width = Some(self.size_px.max(12.0));
        }
        if modifiers.height.is_none() {
            modifiers.height = Some(self.size_px.max(12.0));
        }
        leaf_node(next_id, "CircularProgress", Some(label), modifiers)
    }
}

/// Material 3 chip variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChipKind {
    #[default]
    Assist,
    Filter,
    Input,
}

/// Compact interactive chip for actions, filters, or input tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chip {
    pub label: String,
    pub kind: ChipKind,
    pub selected: bool,
    pub enabled: bool,
    pub dismissible: bool,
    pub modifiers: ViewModifier,
}

impl Chip {
    #[must_use]
    pub fn assist(label: impl Into<String>) -> Self {
        Self::new(label, ChipKind::Assist, false, false)
    }
    #[must_use]
    pub fn filter(label: impl Into<String>, selected: bool) -> Self {
        Self::new(label, ChipKind::Filter, selected, false)
    }
    #[must_use]
    pub fn input(label: impl Into<String>) -> Self {
        Self::new(label, ChipKind::Input, false, true)
    }
    fn new(label: impl Into<String>, kind: ChipKind, selected: bool, dismissible: bool) -> Self {
        Self {
            label: label.into(),
            kind,
            selected,
            enabled: true,
            dismissible,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn toggle_selected(&mut self) -> bool {
        if self.enabled && self.kind == ChipKind::Filter {
            self.selected = !self.selected;
        }
        self.selected
    }
}

impl View for Chip {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let mut modifiers = with_enabled(self.modifiers, self.enabled);
        if self.selected {
            modifiers.selected = Some(true);
        }
        leaf_node(next_id, "Chip", Some(self.label), modifiers)
    }
}

/// Notification badge displaying a dot, short text, or capped numeric count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Badge {
    pub count: Option<u32>,
    pub label: Option<String>,
    pub max_count: u32,
    pub modifiers: ViewModifier,
}

impl Badge {
    #[must_use]
    pub fn dot() -> Self {
        Self {
            count: None,
            label: None,
            max_count: 99,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn count(count: u32) -> Self {
        Self {
            count: Some(count),
            label: None,
            max_count: 99,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn text(label: impl Into<String>) -> Self {
        Self {
            count: None,
            label: Some(label.into()),
            max_count: 99,
            modifiers: ViewModifier::default(),
        }
    }
    #[must_use]
    pub fn max_count(mut self, max_count: u32) -> Self {
        self.max_count = max_count;
        self
    }
    #[must_use]
    pub fn display_text(&self) -> Option<String> {
        if let Some(ref text) = self.label {
            return Some(text.clone());
        }
        self.count.map(|n| {
            if n > self.max_count {
                format!("{}+", self.max_count)
            } else {
                n.to_string()
            }
        })
    }
}

impl View for Badge {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = self.display_text();
        leaf_node(next_id, "Badge", label, self.modifiers)
    }
}

/// Multi-segment mutually exclusive toggle bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SegmentedControl {
    pub segments: Vec<String>,
    pub selected_index: usize,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl SegmentedControl {
    #[must_use]
    pub fn new(segments: Vec<String>, selected_index: usize) -> Self {
        let clamped = if segments.is_empty() {
            0
        } else {
            selected_index.min(segments.len() - 1)
        };
        Self {
            segments,
            selected_index: clamped,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn select(&mut self, index: usize) -> bool {
        if self.enabled && index < self.segments.len() {
            self.selected_index = index;
            true
        } else {
            false
        }
    }
    #[must_use]
    pub fn selected_label(&self) -> Option<&str> {
        self.segments.get(self.selected_index).map(String::as_str)
    }
}

impl SegmentedControl {
    /// Decodes the `(selected_index, segments)` tuple encoded into [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (usize, Vec<&str>) {
        let mut parts = raw.split('\x1f');
        if let Some(first) = parts.next() {
            if let Ok(idx) = first.parse::<usize>() {
                let segs: Vec<&str> = parts.collect();
                if !segs.is_empty() {
                    return (idx.min(segs.len() - 1), segs);
                }
            }
        }
        if raw.is_empty() {
            (0, Vec::new())
        } else {
            (0, vec![raw])
        }
    }
}

impl View for SegmentedControl {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let label = if self.segments.is_empty() {
            None
        } else {
            Some(format!(
                "{}\x1f{}",
                self.selected_index,
                self.segments.join("\x1f")
            ))
        };
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(next_id, "SegmentedControl", label, modifiers)
    }
}

/// Single-select dropdown menu control.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropdownSelect {
    pub options: Vec<String>,
    pub selected_index: Option<usize>,
    pub placeholder: String,
    pub open: bool,
    pub enabled: bool,
    pub modifiers: ViewModifier,
}

impl DropdownSelect {
    #[must_use]
    pub fn new(options: Vec<String>, placeholder: impl Into<String>) -> Self {
        Self {
            options,
            selected_index: None,
            placeholder: placeholder.into(),
            open: false,
            enabled: true,
            modifiers: ViewModifier::default(),
        }
    }
    pub fn toggle_open(&mut self) -> bool {
        if self.enabled {
            self.open = !self.open;
        }
        self.open
    }
    pub fn select(&mut self, index: usize) -> bool {
        if self.enabled && index < self.options.len() {
            self.selected_index = Some(index);
            self.open = false;
            true
        } else {
            false
        }
    }
    pub fn clear(&mut self) {
        self.selected_index = None;
    }
    #[must_use]
    pub fn selected_label(&self) -> Option<&str> {
        self.selected_index
            .and_then(|i| self.options.get(i).map(String::as_str))
    }
}

impl DropdownSelect {
    /// Decodes `(open, selected_index, placeholder, options)` from [`ViewNode::label`].
    #[must_use]
    pub fn decode_label(raw: &str) -> (bool, Option<usize>, &str, Vec<&str>) {
        let mut parts = raw.split('\x1f');
        if let (Some(open_s), Some(sel_s), Some(placeholder)) =
            (parts.next(), parts.next(), parts.next())
        {
            if open_s == "0" || open_s == "1" {
                let open = open_s == "1";
                let options: Vec<&str> = parts.collect();
                let selected = if sel_s == "-" {
                    None
                } else {
                    sel_s.parse::<usize>().ok().filter(|&i| i < options.len())
                };
                return (open, selected, placeholder, options);
            }
        }
        (false, None, raw, Vec::new())
    }
}

impl View for DropdownSelect {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let open = if self.open { "1" } else { "0" };
        let sel = self
            .selected_index
            .map_or_else(|| "-".to_owned(), |i| i.to_string());
        let label = format!(
            "{open}\x1f{sel}\x1f{}\x1f{}",
            self.placeholder,
            self.options.join("\x1f")
        );
        let modifiers = with_enabled(self.modifiers, self.enabled);
        leaf_node(next_id, "DropdownSelect", Some(label), modifiers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled_of(view: impl View) -> Option<bool> {
        let mut next = 1;
        view.into_node(&mut next).modifiers.enabled
    }

    #[test]
    fn disabled_controls_propagate_enabled_into_modifiers() {
        assert_eq!(enabled_of(Switch::new(true).enabled(false)), Some(false));
        assert_eq!(
            enabled_of(Checkbox::new("A", true).enabled(false)),
            Some(false)
        );
        assert_eq!(
            enabled_of(Slider::new(0.5, 0.0, 1.0).enabled(false)),
            Some(false)
        );
        let radio = RadioGroup {
            enabled: false,
            ..RadioGroup::new(vec!["a".into()], Some(0))
        };
        assert_eq!(enabled_of(radio), Some(false));
    }

    #[test]
    fn enabled_controls_leave_modifier_default_for_zero_work_frames() {
        assert_eq!(enabled_of(Switch::new(true)), None);
        assert_eq!(enabled_of(Checkbox::new("A", true)), None);
        assert_eq!(enabled_of(Slider::new(0.5, 0.0, 1.0)), None);
    }
}
