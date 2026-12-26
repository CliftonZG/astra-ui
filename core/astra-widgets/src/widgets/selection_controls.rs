//! Multi-option selection controls: [`SegmentedControl`] and [`DropdownSelect`].

use super::form_controls::{leaf_node, with_enabled};
use crate::view::{View, ViewModifier, ViewNode};
use serde::{Deserialize, Serialize};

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
