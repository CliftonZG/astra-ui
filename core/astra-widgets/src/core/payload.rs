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

/// Strongly typed widget discriminant covering every built-in Astra node kind plus
/// [`WidgetKind::Custom`] for extension widgets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WidgetKind {
    VStack,
    HStack,
    ZStack,
    Grid,
    Container,
    Box,
    Spacer,
    Divider,
    VDivider,
    SplitPane,
    SplitDivider,
    Dock,
    DockPane,
    DockTabBar,
    DockTabItem,
    DockTab,
    Scaffold,
    NavigationRail,
    NavigationDrawer,
    ModalBottomSheet,
    Dialog,
    AlertDialog,
    Popover,
    Tooltip,
    ContextMenu,
    DragWindowArea,
    DragResizeWindowArea,
    ScrollView,
    LazyColumn,
    LazyRow,
    List,
    Text,
    RichText,
    Icon,
    Dot,
    Image,
    Gradient,
    Canvas,
    Button,
    TextField,
    TextEditor,
    TextArea,
    Switch,
    Checkbox,
    RadioGroup,
    Slider,
    RangeSlider,
    ProgressBar,
    CircularProgress,
    Badge,
    Chip,
    SegmentedControl,
    DropdownSelect,
    Skeleton,
    DragValue,
    Knob,
    Spinbox,
    TabRow,
    Custom(String),
}

impl WidgetKind {
    /// Parses a stringly-typed `ViewNode::kind` into a strongly typed [`WidgetKind`].
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw {
            "VStack" => Self::VStack,
            "HStack" => Self::HStack,
            "ZStack" => Self::ZStack,
            "Grid" => Self::Grid,
            "Container" => Self::Container,
            "Box" => Self::Box,
            "Spacer" => Self::Spacer,
            "Divider" => Self::Divider,
            "VDivider" => Self::VDivider,
            "SplitPane" => Self::SplitPane,
            "SplitDivider" => Self::SplitDivider,
            "Dock" => Self::Dock,
            "DockPane" => Self::DockPane,
            "DockTabBar" => Self::DockTabBar,
            "DockTabItem" => Self::DockTabItem,
            "DockTab" => Self::DockTab,
            "Scaffold" => Self::Scaffold,
            "NavigationRail" => Self::NavigationRail,
            "NavigationDrawer" => Self::NavigationDrawer,
            "ModalBottomSheet" => Self::ModalBottomSheet,
            "Dialog" => Self::Dialog,
            "AlertDialog" => Self::AlertDialog,
            "Popover" => Self::Popover,
            "Tooltip" => Self::Tooltip,
            "ContextMenu" => Self::ContextMenu,
            "DragWindowArea" => Self::DragWindowArea,
            "DragResizeWindowArea" => Self::DragResizeWindowArea,
            "ScrollView" => Self::ScrollView,
            "LazyColumn" => Self::LazyColumn,
            "LazyRow" => Self::LazyRow,
            "List" => Self::List,
            "Text" => Self::Text,
            "RichText" => Self::RichText,
            "Icon" => Self::Icon,
            "Dot" => Self::Dot,
            "Image" => Self::Image,
            "Gradient" => Self::Gradient,
            "Canvas" => Self::Canvas,
            "Button" => Self::Button,
            "TextField" => Self::TextField,
            "TextEditor" => Self::TextEditor,
            "TextArea" => Self::TextArea,
            "Switch" => Self::Switch,
            "Checkbox" => Self::Checkbox,
            "RadioGroup" => Self::RadioGroup,
            "Slider" => Self::Slider,
            "RangeSlider" => Self::RangeSlider,
            "ProgressBar" => Self::ProgressBar,
            "CircularProgress" => Self::CircularProgress,
            "Badge" => Self::Badge,
            "Chip" => Self::Chip,
            "SegmentedControl" => Self::SegmentedControl,
            "DropdownSelect" => Self::DropdownSelect,
            "Skeleton" => Self::Skeleton,
            "DragValue" => Self::DragValue,
            "Knob" => Self::Knob,
            "Spinbox" => Self::Spinbox,
            "TabRow" => Self::TabRow,
            other => Self::Custom(other.to_owned()),
        }
    }

    /// Returns the canonical string tag for this [`WidgetKind`].
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::VStack => "VStack",
            Self::HStack => "HStack",
            Self::ZStack => "ZStack",
            Self::Grid => "Grid",
            Self::Container => "Container",
            Self::Box => "Box",
            Self::Spacer => "Spacer",
            Self::Divider => "Divider",
            Self::VDivider => "VDivider",
            Self::SplitPane => "SplitPane",
            Self::SplitDivider => "SplitDivider",
            Self::Dock => "Dock",
            Self::DockPane => "DockPane",
            Self::DockTabBar => "DockTabBar",
            Self::DockTabItem => "DockTabItem",
            Self::DockTab => "DockTab",
            Self::Scaffold => "Scaffold",
            Self::NavigationRail => "NavigationRail",
            Self::NavigationDrawer => "NavigationDrawer",
            Self::ModalBottomSheet => "ModalBottomSheet",
            Self::Dialog => "Dialog",
            Self::AlertDialog => "AlertDialog",
            Self::Popover => "Popover",
            Self::Tooltip => "Tooltip",
            Self::ContextMenu => "ContextMenu",
            Self::DragWindowArea => "DragWindowArea",
            Self::DragResizeWindowArea => "DragResizeWindowArea",
            Self::ScrollView => "ScrollView",
            Self::LazyColumn => "LazyColumn",
            Self::LazyRow => "LazyRow",
            Self::List => "List",
            Self::Text => "Text",
            Self::RichText => "RichText",
            Self::Icon => "Icon",
            Self::Dot => "Dot",
            Self::Image => "Image",
            Self::Gradient => "Gradient",
            Self::Canvas => "Canvas",
            Self::Button => "Button",
            Self::TextField => "TextField",
            Self::TextEditor => "TextEditor",
            Self::TextArea => "TextArea",
            Self::Switch => "Switch",
            Self::Checkbox => "Checkbox",
            Self::RadioGroup => "RadioGroup",
            Self::Slider => "Slider",
            Self::RangeSlider => "RangeSlider",
            Self::ProgressBar => "ProgressBar",
            Self::CircularProgress => "CircularProgress",
            Self::Badge => "Badge",
            Self::Chip => "Chip",
            Self::SegmentedControl => "SegmentedControl",
            Self::DropdownSelect => "DropdownSelect",
            Self::Skeleton => "Skeleton",
            Self::DragValue => "DragValue",
            Self::Knob => "Knob",
            Self::Spinbox => "Spinbox",
            Self::TabRow => "TabRow",
            Self::Custom(s) => s.as_str(),
        }
    }

    #[must_use]
    pub const fn is_focusable_control(&self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Switch
                | Self::Checkbox
                | Self::RadioGroup
                | Self::Slider
                | Self::RangeSlider
                | Self::Chip
                | Self::SegmentedControl
                | Self::DropdownSelect
                | Self::DragValue
                | Self::Knob
                | Self::Spinbox
                | Self::TabRow
                | Self::TextField
                | Self::TextEditor
                | Self::TextArea
                | Self::SplitDivider
        )
    }

    #[must_use]
    pub const fn is_text_input(&self) -> bool {
        matches!(self, Self::TextField | Self::TextEditor | Self::TextArea)
    }

    #[must_use]
    pub const fn is_scroll_container(&self) -> bool {
        matches!(
            self,
            Self::ScrollView | Self::LazyColumn | Self::LazyRow | Self::List
        )
    }
}

impl crate::view::ViewNode {
    /// Returns the strongly typed [`WidgetKind`] for this node.
    #[must_use]
    pub fn typed_kind(&self) -> WidgetKind {
        WidgetKind::parse(&self.kind)
    }

    /// Parses this node's runtime state into a strongly typed [`ControlState`], if applicable.
    #[must_use]
    pub fn typed_state(&self) -> Option<ControlState> {
        ControlState::from_node_parts(
            &self.kind,
            self.label.as_deref().unwrap_or(""),
            self.modifiers.selected,
        )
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

    #[test]
    fn widget_kind_roundtrips_built_ins_and_custom() {
        for tag in [
            "VStack",
            "HStack",
            "Button",
            "TextField",
            "SegmentedControl",
            "DropdownSelect",
            "RadioGroup",
            "TabRow",
            "Canvas",
            "Spinbox",
            "RangeSlider",
            "Knob",
            "DragValue",
            "Chip",
            "MyCustomWidget",
        ] {
            let k = WidgetKind::parse(tag);
            assert_eq!(k.as_str(), tag);
        }
        assert!(WidgetKind::SegmentedControl.is_focusable_control());
        assert!(WidgetKind::TextEditor.is_text_input());
        assert!(WidgetKind::LazyColumn.is_scroll_container());
        assert!(!WidgetKind::Text.is_focusable_control());
    }
}
