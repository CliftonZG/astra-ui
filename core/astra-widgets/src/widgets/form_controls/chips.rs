use super::*;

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
