//! Declarative `View` trait, SwiftUI/Compose-style widgets, navigation, and O(1) virtual lists.
//!
//! # Example
//!
//! ```rust
//! use astra_widgets::{Button, ButtonStyle, Text, VStack, VirtualListModel, WidgetTree};
//!
//! let mut tree = WidgetTree::new();
//! let root = VStack::new(16.0)
//!     .push(Text::new("My Counter").font_size(28.0).bold())
//!     .push(Button::new("Increment").style(ButtonStyle::Primary))
//!     .padding(24.0)
//!     .width_fill();
//!
//! tree.mount(root);
//! assert_eq!(tree.node_count(), 3);
//!
//! let list = VirtualListModel::new(100_000, 32, 3);
//! let range = list.visible_range(3200, 640);
//! assert!(range.end - range.start < 35);
//! ```

pub mod core;
pub mod layout;
pub mod overlay;
pub mod scroll;
pub mod text;
pub mod widgets;

pub use keymap::{Action, ActionDispatcher, KeyBindingInfo, KeyMatch, Keymap};
pub use canvas::Canvas;
pub use chrome::{DragResizeWindowArea, DragWindowArea, ResizeEdge};
pub use core::identity;
pub use core::{
    callbacks, keymap, modifier_types, modifiers, payload, pseudoclass, semantics, shared_string,
    shortcuts, transform_spec, view,
};
pub use payload::{
    ControlState, DragValueState, DropdownState, KnobState, RadioGroupState, RangeSliderState,
    SegmentedState, SpinboxState, TabRowState, WidgetKind,
};
pub use modifiers::{either_view, EitherView};
pub use dock::{
    dock as dock_view, dock_titled, BoundaryAxis, DockBoundary, DockLayout, DockPaneRect,
    DockPanel, DockSpec, DockView,
};
pub use layout::dock;
pub use layout::list_detail::{ListDetail, ListDetailLayout};
pub use layout::pane_grid;
pub use layout::{
    chrome, extent_cache, layout_widgets, lazy_controller, list_detail, navigation, split_pane,
    virtual_list,
};
pub use overlay::{overlay_layout, overlays};
pub use pane_grid::{PaneGrid, PaneId, PaneRect, SplitAxis};
pub use placeholders::{Skeleton, SkeletonAnimation};
pub use pro_controls::{Avatar, Knob, Rating, Spinbox, XYPad};
pub use pseudoclass::{resolve_style_token, PseudoClass, StyleRule};
pub use rope_buffer::RopeBuffer;
pub use scroll::{scroll_2d, scrollbar_style};
pub use semantics::SemanticsRoleTag;
pub use shared_string::SharedString;
pub use table::{TableModel, VirtualTableColumn};
pub use text::{caret_blink, code_metrics, editable_text, rope_buffer, unicode_text};
pub use tree_table::{FlatTreeRow, TreeTableRow, VirtualTreeTableModel};
pub use value_controls::{ColorPicker, DragValue, RangeSlider};
pub use widgets::{
    canvas, controls, data_viz, form_controls, ide_controls, pro_controls, rich_controls, table,
    tree_table, value_controls,
};
pub use widgets::{placeholders, wrappers};
pub use wrappers::WrapperView;

pub use callbacks::{
    clear_click_handlers, clear_window_click_handlers, current_field_value, invoke_click_handler,
    invoke_slider_handler, invoke_text_handler, is_click_action, is_slider_action, is_text_action,
    publish_field_values, register_click_handler, register_slider_handler, register_text_handler,
    request_scroll_offset, request_set_field_value, set_active_callback_window,
    take_pending_field_writes, take_pending_scrolls, CallbackBus,
};
pub use caret_blink::{CaretBlinkMode, CaretBlinkState};
pub use code_metrics::CodeEditorMetrics;
pub use controls::{Button, HStack, Text, TextField, VStack, ZStack};
pub use data_viz::{
    BarChartModel, BarDatum, DataPoint, PieArc, PieChartModel, PieSlice, SparklineModel,
};
pub use editable_text::EditableTextState;
pub use extent_cache::ExtentCache;
pub use form_controls::{
    Badge, Checkbox, Chip, ChipKind, CircularProgress, DropdownSelect, ProgressBar, RadioGroup,
    SegmentedControl, Slider, Switch,
};
pub use ide_controls::{ScrollState, ScrollThumbMetrics, TextInputState, TreeNode, TreeViewState};
pub use layout_widgets::{
    Accordion, AccordionSection, LazyGridState, LazyListState, NavigationDrawer, NavigationRail,
    Scaffold, TabItem, TabRow,
};
pub use lazy_controller::{LazyListController, LazyViewportPlan, ScrollAnchor};
pub use modifier_types::{CrossAlign, FlowDirection, FontWeightMode, MainJustify, TextAlignMode};
pub use modifiers::{ModifiedView, ViewExt};
pub use navigation::{NavRoute, NavigationStack, TabBar};
pub use overlay_layout::{OverlayRect, TooltipState};
pub use overlays::{
    AlertDialog, ContextMenu, Dialog, MenuItem, ModalBottomSheet, OverlayPlacement, Popover,
    SheetDetent, SnackbarHost, ToastMessage, ToastQueue, ToastSeverity, Tooltip,
};
pub use rich_controls::{
    CalendarDate, ColorPickerState, DatePickerState, DragDropState, SortColumn, SortDirection,
    TableColumn, TableState,
};
pub use scroll_2d::{
    ScrollAxis, ScrollPhase, ScrollPhysics, ScrollState2D, ScrollbarStyle, ScrollbarVisibility,
};
pub use shortcuts::{FormFieldState, Shortcut, ShortcutRegistry, ValidationState};
pub use split_pane::{
    hsplit, split_pane, vsplit, DividerStyle, SplitOrientation, SplitPane, SplitPaneView, SplitSpec,
};
pub use transform_spec::{NodeTransform2D, OverflowClip, PositionMode};
pub use view::{ButtonStyle, DropShadow, HoverStyle, View, ViewId, ViewModifier, ViewNode, WidgetTree};
pub use virtual_list::{DataGridModel, LazyMetrics, VirtualListModel, VirtualRange};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_stack_preserves_root() {
        let mut nav = NavigationStack::new(NavRoute {
            path: "/".into(),
            title: "Home".into(),
        });
        assert!(nav.pop().is_none());
        nav.push(NavRoute {
            path: "/settings".into(),
            title: "Settings".into(),
        });
        assert_eq!(nav.depth(), 2);
        assert_eq!(nav.pop().unwrap().path, "/settings");
        assert_eq!(nav.current().unwrap().path, "/");
    }

    #[test]
    fn virtual_list_caps_mounted_items_for_huge_collections() {
        let model = VirtualListModel::new(1_000_000, 28, 2);
        let range = model.visible_range(28_000, 560);
        assert_eq!(range.start, 998);
        assert_eq!(range.end, 1023);
    }

    #[test]
    fn text_input_and_tree_view_behave_cleanly() {
        let mut input = TextInputState::new("fn main()");
        input.move_left();
        input.insert_char('x');
        assert_eq!(input.text, "fn main(x)");
        input.backspace();
        assert_eq!(input.text, "fn main()");
        assert_eq!(input.line_col(), (1, 9));

        let mut tree = TreeViewState::new(vec![
            TreeNode {
                id: "src".into(),
                label: "src".into(),
                is_dir: true,
                depth: 0,
                expanded: false,
            },
            TreeNode {
                id: "lib".into(),
                label: "lib.rs".into(),
                is_dir: false,
                depth: 1,
                expanded: false,
            },
        ]);
        assert_eq!(tree.visible_nodes().len(), 1);
        tree.toggle_expand("src");
        assert_eq!(tree.visible_nodes().len(), 2);
    }

    #[test]
    fn view_ext_applies_uniform_modifiers_to_any_widget() {
        let mut tree = WidgetTree::new();
        let sw = Switch::new(true)
            .label("Glass")
            .pad(12.0)
            .rounded(8.0)
            .fill_width()
            .on_click_id("toggle_glass");
        tree.mount(sw);
        let root = tree.root().unwrap();
        assert_eq!(root.modifiers.padding, Some(12.0));
        assert_eq!(root.modifiers.corner_radius, Some(8.0));
        assert!(root.modifiers.width_fill);
        assert_eq!(root.modifiers.on_click.as_deref(), Some("toggle_glass"));
    }
}
