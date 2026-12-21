//! Astra UI — declarative, reactive, retained-mode cross-platform Rust UI framework.
//!
//! Coordinates the 7-stage incremental pipeline across independently designed subsystems:
//! Reactive -> Style -> Layout -> Paint -> Composite -> Present.
//!
//! # Example
//!
//! ```rust
//! use astra::prelude::*;
//!
//! let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
//! let root = VStack::new(16.0)
//!     .push(Text::new("Hello Astra"))
//!     .push(Button::new("Click").style(ButtonStyle::Primary))
//!     .padding(24.0);
//!
//! let frame = app.mount_and_render(root, Constraints { max_width: 800.0, max_height: 600.0 });
//! assert!(frame.layouts_recomputed > 0);
//! ```

pub mod ui;

pub use astra_animation as animation;
pub use astra_devtools as devtools;
pub use astra_macros::component;
pub use astra_platform as platform;
pub use astra_reactive as reactive;
pub use astra_render as render;
pub use astra_style_layout as style_layout;
pub use astra_widgets as widgets;

use astra_devtools::{DevToolsInspector, FrameProfile};
use astra_platform::SemanticsTree;
use astra_reactive::{ReactiveRuntime, ScopeId};
use astra_render::{ColorRgba, DisplayList, DrawCommand, HeadlessBackend, Rect, RenderBackend, RenderTree, ResourcePool};
use astra_style_layout::{Constraints, FlexDirection, LayoutNode, LayoutTree, SelectorState, Style, StyleSheet, StyleTree, ThemeTokens};
use astra_widgets::{View, ViewNode, WidgetTree};

/// Convenience re-exports for building Astra UI applications.
pub mod prelude {
    pub use crate::ui::{
        button, checkbox, hstack, progress_bar, slider, switch, text, vstack, zstack,
    };
    pub use crate::{col, component, row, AstraApp};
    pub use astra_animation::{
        Animatable, AnimatedVisibilityState, AnimationClock, AnimationId, CubicBezier, Keyframe,
        KeyframeTrack, Lerp, MotionScheme, ReducedMotionPolicy, SpringSpec, SpringState,
        StaggerConfig, TweenSpec,
    };
    pub use astra_platform::{
        format_currency, format_date, format_number, format_percent, plural_category,
        AccessibilityAnnouncement, AccessibilityBridgePort, AdaptiveTokens, DateStyle,
        DesignLanguage, DisplayId, DisplayInfo, DynamicColorRoles, DynamicColorSource,
        FileDialogFilter, FileDialogOptions, FileDialogPort, GesturePhase, HapticCapabilities,
        HapticEffect, HapticPolicy, HapticPort, HapticStep, HapticStyle, KeyValueStoragePort,
        LayoutDirection, Locale, MemoryKeyValueStorage, MultiWindowRegistry, NoopAccessibilityBridge, NoopFileDialogPort, NumberFormatOptions,
        PlatformKind, PluralCategory, PluralForms, ResourceKey, ResponsiveBreakpoint,
        SafeAreaInsets, SoftKeyboardPort, StringCatalog, SystemThemePort, SystemThemeSnapshot,
        ThemeSource, ZoomAnchor, ZoomState,
    };
    pub use astra_reactive::{
        batch, batch_updates, effect, memo, on_cleanup, provide_context, signal, transaction,
        untrack, untracked, use_context, with_reactive_scope, CxMemo, CxSignal, Effect, Memo,
        ReactiveRuntime, Resource, Signal, State, Store,
    };
    pub use astra_render::{
        hairline_width, BackdropMaterial, EffectPolicy, EffectQuality, FramePlan, LayerId,
        TextAlign,
    };
    pub use astra_style_layout::{
        mirror_rect_x, Alignment, Color, Constraints, FontWeight, GridTemplate, Length,
        LogicalEdges, Material3ColorScheme, MediaQuery, Overflow, ShapeMorph, ShapeScale,
        StateLayerRole, Style, StyleSheet, TextOverflow, TextWrap, ThemeTokens, TonalPalette,
        ViewportEnv,
    };
    pub use astra_widgets::{
        Badge, BarChartModel, BarDatum, Button, ButtonStyle, Checkbox, Chip, CodeEditorMetrics,
        DataPoint, Dialog, DropdownSelect, EditableTextState, FormFieldState, HStack, OverlayRect,
        PieArc, PieChartModel, PieSlice, ProgressBar, RadioGroup, Scaffold, ScrollState2D,
        ScrollThumbMetrics, SegmentedControl, Shortcut, ShortcutRegistry, Slider, SnackbarHost,
        SparklineModel, Switch, TabRow, Text, TooltipState, VStack, ValidationState, View, ViewExt,
        VirtualListModel, ZStack,
    };
}

/// Top-level coordinator driving Astra's incremental 7-stage frame pipeline.
pub struct AstraApp {
    pub runtime: ReactiveRuntime,
    pub root_scope: ScopeId,
    pub theme: ThemeTokens,
    pub stylesheet: StyleSheet,
    pub widgets: WidgetTree,
    pub styles: StyleTree,
    pub layout: LayoutTree,
    pub render: RenderTree,
    pub resources: ResourcePool,
    pub semantics: SemanticsTree,
    pub devtools: DevToolsInspector,
    pub backend: HeadlessBackend,
    frame_index: u64,
}

impl AstraApp {
    /// Creates a new Astra application coordinator with the given theme and stylesheet.
    #[must_use]
    pub fn new(theme: ThemeTokens, stylesheet: StyleSheet) -> Self {
        let runtime = ReactiveRuntime::new();
        let root_scope = runtime.create_scope(None);
        Self {
            runtime,
            root_scope,
            theme,
            stylesheet,
            widgets: WidgetTree::new(),
            styles: StyleTree::new(),
            layout: LayoutTree::new(),
            render: RenderTree::new(),
            resources: ResourcePool::new(),
            semantics: SemanticsTree::new(),
            devtools: DevToolsInspector::new(),
            backend: HeadlessBackend::default(),
            frame_index: 0,
        }
    }

    /// Mounts a declarative root [`View`], lowers it into style/layout/render trees, and executes one frame.
    pub fn mount_and_render(&mut self, view: impl View, constraints: Constraints) -> FrameProfile {
        let root_id = self.widgets.mount(view);
        if let Some(root) = self.widgets.root().cloned() {
            self.lower_view_node(&root, None);
        }
        self.render_frame(root_id.0, constraints)
    }

    /// Executes the incremental Style -> Layout -> Paint -> Composite -> Present pass.
    pub fn render_frame(&mut self, root_id: u64, constraints: Constraints) -> FrameProfile {
        self.frame_index += 1;
        let style_stats = self.styles.recalculate_dirty(&self.theme, &self.stylesheet);
        let layout_stats = self.layout.compute_layout(root_id, constraints);

        let paint_stats = self.render.rebuild_dirty_only(|id, rect| {
            let mut dl = DisplayList::new();
            let color = self
                .styles
                .computed(id)
                .map_or(ColorRgba { r: 0.16, g: 0.47, b: 0.91, a: 1.0 }, |s| ColorRgba {
                    r: s.background.r,
                    g: s.background.g,
                    b: s.background.b,
                    a: s.background.a,
                });
            dl.push(DrawCommand::FillRect { rect, color });
            dl
        });

        let viewport = Rect::new(0.0, 0.0, constraints.max_width, constraints.max_height);
        let composed = self.render.compose(viewport);
        self.backend.begin_frame();
        self.backend.submit_display_list(&composed);
        self.backend.present();

        self.devtools.record_frame(
            self.frame_index,
            style_stats.recalculated,
            layout_stats.recomputed,
            paint_stats.repainted,
            paint_stats.reused,
            self.resources.estimated_bytes(),
        );
        *self.devtools.last_frame().expect("frame recorded")
    }

    fn lower_view_node(&mut self, node: &ViewNode, parent_id: Option<u64>) {
        let mut style = Style::new();
        if let Some(p) = node.modifiers.padding {
            style = style.padding(p);
        }
        if let Some(fs) = node.modifiers.font_size {
            style = style.font_size(fs);
        }
        if node.modifiers.width_fill {
            style = style.width(astra_style_layout::Length::Fill);
        }
        if let Some(cr) = node.modifiers.corner_radius {
            style = style.corner_radius(cr);
        }

        let classes = node
            .modifiers
            .style_class
            .iter()
            .cloned()
            .collect::<Vec<_>>();
        self.styles.upsert(node.id.0, classes, SelectorState::Normal, style);

        let mut layout_node = match node.kind.as_str() {
            "VStack" => LayoutNode::flex(node.id.0, FlexDirection::Column, node.spacing),
            "HStack" => LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing),
            "Text" => LayoutNode::leaf(node.id.0, 160.0, 28.0),
            "Button" => LayoutNode::leaf(node.id.0, 120.0, 38.0),
            _ => LayoutNode::leaf(node.id.0, 100.0, 36.0),
        };
        layout_node.parent = parent_id;
        self.layout.insert(layout_node);
        if let Some(pid) = parent_id {
            self.layout.attach_child(pid, node.id.0);
        }

        self.render.insert(node.id.0, Rect::new(0.0, 0.0, 100.0, 40.0), None);
        for child in &node.children {
            self.lower_view_node(child, Some(node.id.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::prelude::*;

    #[component]
    fn counter_view(count: i32) -> impl View {
        VStack::new(16.0)
            .push(Text::new("My Counter").font_size(28.0).font_weight("Bold"))
            .push(Text::new(format!("Count: {count}")).font_size(20.0))
            .push(Button::new("Increment").style(ButtonStyle::Primary))
            .padding(24.0)
            .width_fill()
    }

    #[test]
    fn second_frame_reuses_clean_nodes() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let constraints = Constraints {
            max_width: 800.0,
            max_height: 600.0,
        };
        let first = app.mount_and_render(counter_view(0), constraints);
        assert_eq!(first.nodes_repainted, 4);
        assert_eq!(first.nodes_reused, 0);

        let second = app.render_frame(1, constraints);
        assert_eq!(second.styles_recalculated, 0);
        assert_eq!(second.layouts_recomputed, 0);
        assert_eq!(second.nodes_repainted, 0);
        assert_eq!(second.nodes_reused, 4);
    }

    #[test]
    fn ergonomic_builders_and_layout_macros_mount_cleanly() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let view = col![12.0;
            text("Preferences").font_size(22.0),
            row![8.0;
                switch("Liquid Glass", true),
                checkbox("Reduce Motion", false),
                slider(0.5, 0.0, 1.0),
                progress_bar(0.75),
                button("Apply").style(ButtonStyle::Primary),
            ],
        ]
        .padding(16.0);

        let first = app.mount_and_render(
            view,
            Constraints {
                max_width: 960.0,
                max_height: 600.0,
            },
        );
        assert_eq!(first.nodes_repainted, 8);
    }
}
