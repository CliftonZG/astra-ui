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

/// Font weight/style preset for text widgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FontWeightMode {
    Light,
    #[default]
    Regular,
    Medium,
    SemiBold,
    Bold,
    Italic,
}
