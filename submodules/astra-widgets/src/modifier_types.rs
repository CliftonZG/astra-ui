//! Typed layout and typography modifier enums replacing stringly-typed `Option<String>` fields.

use serde::{Deserialize, Serialize};

/// Cross-axis alignment for flex and stack containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CrossAlign {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

impl From<&str> for CrossAlign {
    fn from(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" | "middle" => Self::Center,
            "end" | "bottom" | "right" => Self::End,
            "stretch" => Self::Stretch,
            _ => Self::Start,
        }
    }
}

/// Main-axis distribution for flex containers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MainJustify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

impl From<&str> for MainJustify {
    fn from(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" => Self::Center,
            "end" | "right" | "bottom" => Self::End,
            "space_between" | "space-between" | "between" => Self::SpaceBetween,
            "space_around" | "space-around" | "around" => Self::SpaceAround,
            _ => Self::Start,
        }
    }
}

/// Subtree layout direction override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowDirection {
    Ltr,
    Rtl,
}

/// Text alignment inside a text run or paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextAlignMode {
    #[default]
    Start,
    Center,
    End,
    Left,
    Right,
}

/// Font weight preset for text widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FontWeightMode {
    Light,
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
}
