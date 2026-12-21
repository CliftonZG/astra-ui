//! Astra UI — declarative, reactive, retained-mode cross-platform Rust UI framework.
//!
//! Coordinates the 7-stage incremental pipeline across independently designed subsystems:
//! Reactive -> Style -> Layout -> Paint -> Composite -> Present -> HitTest.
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

pub mod hit_test;
pub mod painter;
pub mod reconcile;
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
use astra_platform::{SemanticsNode, SemanticsState, SemanticsTree};
use astra_reactive::{ReactiveRuntime, ScopeId};
use astra_render::{DisplayList, HeadlessBackend, Rect, RenderBackend, RenderTree, ResourcePool};
use astra_style_layout::{
    Constraints, Edges, FlexDirection, LayoutNode, LayoutTree, SelectorState, StyleSheet,
    StyleTree, ThemeTokens,
};
use astra_widgets::{View, ViewNode, WidgetTree};
use hit_test::HitTestTree;
use painter::{measure_view_node, paint_view_node, PaintFlags};
use reconcile::{
    build_style, collect_nodes, diff_same_topology, semantics_role_for, PrebuiltView,
    ReconcileStats,
};
use std::collections::BTreeMap;

/// Convenience re-exports for building Astra UI applications.
pub mod prelude {
    pub use crate::hit_test::{HitTarget, HitTestTree};
    pub use crate::reconcile::{NodePatch, ReconcileStats};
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
        LayoutDirection, Locale, MemoryKeyValueStorage, MultiWindowRegistry,
        NoopAccessibilityBridge, NoopFileDialogPort, NumberFormatOptions, PlatformKind,
        PluralCategory, PluralForms, ResourceKey, ResponsiveBreakpoint, SafeAreaInsets,
        SoftKeyboardPort, StringCatalog, SystemThemePort, SystemThemeSnapshot, ThemeSource,
        ZoomAnchor, ZoomState,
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
    pub hit_targets: HitTestTree,
    nodes: BTreeMap<u64, ViewNode>,
    last_rects: BTreeMap<u64, Rect>,
    last_display_list: DisplayList,
    last_reconcile: ReconcileStats,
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
            hit_targets: HitTestTree::new(),
            nodes: BTreeMap::new(),
            last_rects: BTreeMap::new(),
            last_display_list: DisplayList::new(),
            last_reconcile: ReconcileStats::default(),
            frame_index: 0,
        }
    }

    /// Mounts a declarative root [`View`], lowers it into style/layout/render/semantics trees,
    /// and executes one frame.
    pub fn mount_and_render(&mut self, view: impl View, constraints: Constraints) -> FrameProfile {
        let root_id = self.widgets.mount(view);
        self.nodes.clear();
        self.last_rects.clear();
        if let Some(root) = self.widgets.root().cloned() {
            self.lower_view_node(&root, None);
        }
        self.last_reconcile = ReconcileStats {
            unchanged: 0,
            patched: 0,
            remounted: true,
        };
        self.render_frame(root_id.0, constraints)
    }

    /// Reconciles `view` against the retained tree in place, patching ONLY changed nodes.
    /// Falls back to [`Self::mount_and_render`] automatically when the tree topology changes.
    pub fn reconcile_and_render(
        &mut self,
        view: impl View,
        constraints: Constraints,
    ) -> FrameProfile {
        let mut next_id = 1;
        let incoming = view.into_node(&mut next_id);
        if self.nodes.is_empty() {
            return self.mount_view_node(incoming, constraints);
        }

        let mut patches = Vec::new();
        let Some(unchanged) = diff_same_topology(&incoming, &self.nodes, &mut patches) else {
            return self.mount_view_node(incoming, constraints);
        };

        let root_id = incoming.id.0;
        let mut incoming_map = BTreeMap::new();
        collect_nodes(&incoming, &mut incoming_map);

        for patch in &patches {
            let Some(node) = incoming_map.get(&patch.id) else {
                continue;
            };
            if patch.style_changed {
                let style = build_style(node);
                let classes = node.modifiers.style_class.iter().cloned().collect::<Vec<_>>();
                self.styles.upsert(node.id.0, classes, SelectorState::Normal, style);
            }
            if patch.layout_changed {
                let (iw, ih) = measure_view_node(node);
                self.layout.set_intrinsic_size(node.id.0, iw, ih);
            }
            if patch.semantics_changed {
                self.semantics.upsert(SemanticsNode {
                    id: node.id.0,
                    role: semantics_role_for(&node.kind),
                    label: node.label.clone().unwrap_or_default(),
                    state: SemanticsState::default(),
                    children: node.children.iter().map(|c| c.id.0).collect(),
                });
            }
            if patch.paint_changed {
                self.render.mark_paint_dirty(node.id.0);
            }
            self.nodes.insert(node.id.0, (*node).clone());
        }

        self.last_reconcile = ReconcileStats {
            unchanged,
            patched: patches.len(),
            remounted: false,
        };
        self.render_frame(root_id, constraints)
    }

    /// Returns reconciliation statistics from the most recent mount/reconcile pass.
    #[must_use]
    pub fn last_reconcile_stats(&self) -> ReconcileStats {
        self.last_reconcile
    }

    fn mount_view_node(&mut self, incoming: ViewNode, constraints: Constraints) -> FrameProfile {
        let root_id = self.widgets.mount(PrebuiltView(incoming));
        self.nodes.clear();
        self.last_rects.clear();
        if let Some(root) = self.widgets.root().cloned() {
            self.lower_view_node(&root, None);
        }
        self.last_reconcile = ReconcileStats {
            unchanged: 0,
            patched: 0,
            remounted: true,
        };
        self.render_frame(root_id.0, constraints)
    }

    /// Executes the incremental Style -> Layout -> SyncBounds -> Paint -> Composite -> Present pass.
    pub fn render_frame(&mut self, root_id: u64, constraints: Constraints) -> FrameProfile {
        self.frame_index += 1;
        let style_stats = self.styles.recalculate_dirty(&self.theme, &self.stylesheet);
        let layout_stats = self.layout.compute_layout(root_id, constraints);

        if layout_stats.recomputed > 0 {
            let mut bounds_changed = false;
            for &id in self.nodes.keys() {
                if let Some(lr) = self.layout.rect(id) {
                    let next_rect = Rect::new(lr.x, lr.y, lr.width, lr.height);
                    if self.last_rects.get(&id) != Some(&next_rect) {
                        self.last_rects.insert(id, next_rect);
                        self.render.update_bounds(id, next_rect);
                        bounds_changed = true;
                    }
                }
            }
            if bounds_changed {
                if let Some(root) = self.widgets.root() {
                    self.hit_targets.rebuild_from_layout(root, &self.layout);
                }
            }
        }

        let hovered = self.hit_targets.hovered_id();
        let focused = self.hit_targets.focused_id();
        let paint_stats = self.render.rebuild_dirty_only(|id, rect| {
            if let Some(node) = self.nodes.get(&id) {
                let flags = PaintFlags {
                    hovered: hovered == Some(id),
                    focused: focused == Some(id),
                };
                paint_view_node(node, rect, self.styles.computed(id), &self.theme, flags)
            } else {
                DisplayList::new()
            }
        });

        let viewport = Rect::new(0.0, 0.0, constraints.max_width, constraints.max_height);
        let composed = self.render.compose(viewport);
        self.backend.begin_frame();
        self.backend.submit_display_list(&composed);
        self.backend.present();
        self.last_display_list = composed;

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

    /// Updates pointer hover state and marks ONLY changed nodes paint-dirty.
    pub fn pointer_move(&mut self, x: f32, y: f32) -> Option<u64> {
        if let Some((prev, next)) = self.hit_targets.update_hover(x, y) {
            if let Some(id) = prev {
                self.render.mark_paint_dirty(id);
            }
            if let Some(id) = next {
                self.render.mark_paint_dirty(id);
            }
        }
        self.hit_targets.hovered_id()
    }

    /// Dispatches a primary click at `(x, y)`, updating focus and returning any `on_click_id`.
    pub fn pointer_click(&mut self, x: f32, y: f32) -> Option<String> {
        let outcome = self.hit_targets.dispatch_click(x, y);
        if let Some((prev, next)) = outcome.focus_change {
            if let Some(id) = prev {
                self.render.mark_paint_dirty(id);
            }
            if let Some(id) = next {
                self.render.mark_paint_dirty(id);
            }
        }
        outcome.action
    }

    /// Returns the composed [`DisplayList`] produced by the latest frame.
    #[must_use]
    pub fn display_list(&self) -> &DisplayList {
        &self.last_display_list
    }

    fn lower_view_node(&mut self, node: &ViewNode, parent_id: Option<u64>) {
        let style = build_style(node);
        let classes = node.modifiers.style_class.iter().cloned().collect::<Vec<_>>();
        self.styles.upsert(node.id.0, classes, SelectorState::Normal, style);

        let (iw, ih) = measure_view_node(node);
        let mut layout_node = match node.kind.as_str() {
            "VStack" | "ZStack" => LayoutNode::flex(node.id.0, FlexDirection::Column, node.spacing),
            "HStack" => LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing),
            _ => LayoutNode::leaf(node.id.0, iw, ih),
        };
        if let Some(p) = node.modifiers.padding {
            layout_node.padding = Edges::all(p.max(0.0));
        }
        if node.modifiers.width_fill {
            layout_node.width = astra_style_layout::Length::Fill;
        }
        layout_node.parent = parent_id;
        self.layout.insert(layout_node);
        if let Some(pid) = parent_id {
            self.layout.attach_child(pid, node.id.0);
        }

        self.semantics.upsert(SemanticsNode {
            id: node.id.0,
            role: semantics_role_for(&node.kind),
            label: node.label.clone().unwrap_or_default(),
            state: SemanticsState::default(),
            children: node.children.iter().map(|c| c.id.0).collect(),
        });

        self.render.insert(node.id.0, Rect::new(0.0, 0.0, iw, ih), None);
        self.nodes.insert(node.id.0, node.clone());
        for child in &node.children {
            self.lower_view_node(child, Some(node.id.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::prelude::*;
    use astra_render::DrawCommand;

    #[component]
    fn counter_view(count: i32) -> impl View {
        VStack::new(16.0)
            .push(Text::new("My Counter").font_size(28.0).font_weight("Bold"))
            .push(Text::new(format!("Count: {count}")).font_size(20.0))
            .push(Button::new("Increment").style(ButtonStyle::Primary).on_click_id("inc"))
            .padding(24.0)
            .width_fill()
    }

    #[test]
    fn second_frame_reuses_clean_nodes() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let constraints = Constraints { max_width: 800.0, max_height: 600.0 };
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
    fn real_layout_sync_painting_hover_and_click_work_end_to_end() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let constraints = Constraints { max_width: 800.0, max_height: 600.0 };
        app.mount_and_render(counter_view(42), constraints);

        // Layout bounds are actually synced (children stacked vertically, not stuck at y=0).
        let title_r = app.layout.rect(2).unwrap();
        let count_r = app.layout.rect(3).unwrap();
        let btn_r = app.layout.rect(4).unwrap();
        assert!(count_r.y > title_r.y);
        assert!(btn_r.y > count_r.y);

        // Display list contains real AlignedTextRun + RoundedRect commands, not flat FillRects.
        let has_aligned_text = app
            .display_list()
            .commands
            .iter()
            .any(|c| matches!(c, DrawCommand::AlignedTextRun { text, .. } if text == "Increment"));
        assert!(has_aligned_text, "expected real Button text in DisplayList");

        // Hovering the button marks ONLY that single node dirty.
        let bx = btn_r.x + btn_r.width * 0.5;
        let by = btn_r.y + btn_r.height * 0.5;
        assert_eq!(app.pointer_move(bx, by), Some(4));
        let hover_frame = app.render_frame(1, constraints);
        assert_eq!(hover_frame.nodes_repainted, 1);
        assert_eq!(hover_frame.nodes_reused, 3);

        // Clicking inside the laid-out button fires its action ID and focuses it.
        assert_eq!(app.pointer_click(bx, by).as_deref(), Some("inc"));
        assert_eq!(app.hit_targets.focused_id(), Some(4));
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

        let first = app.mount_and_render(view, Constraints { max_width: 960.0, max_height: 600.0 });
        assert_eq!(first.nodes_repainted, 8);
        assert!(app.semantics.len() == 8);
    }

    #[test]
    fn reconcile_and_render_patches_only_changed_node_without_remount() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let constraints = Constraints { max_width: 800.0, max_height: 600.0 };

        let _ = app.reconcile_and_render(counter_view(1), constraints);
        assert!(app.last_reconcile_stats().remounted);

        // Changing only the counter text from "Count: 1" to "Count: 2" must patch ONLY 1 node
        // and leave the root, title, and button completely cached (reused).
        let patched = app.reconcile_and_render(counter_view(2), constraints);
        let rstats = app.last_reconcile_stats();
        assert!(!rstats.remounted);
        assert_eq!(rstats.patched, 1);
        assert_eq!(rstats.unchanged, 3);
        assert_eq!(patched.nodes_repainted, 1);
        assert_eq!(patched.nodes_reused, 3);

        // Calling reconcile with identical state is a zero-work no-op.
        let noop = app.reconcile_and_render(counter_view(2), constraints);
        assert_eq!(app.last_reconcile_stats().patched, 0);
        assert_eq!(noop.nodes_repainted, 0);
        assert_eq!(noop.nodes_reused, 4);

        // Structural change (adding a child) safely triggers remount.
        let expanded = VStack::new(16.0)
            .push(Text::new("My Counter").font_size(28.0).font_weight("Bold"))
            .push(Text::new("Count: 2").font_size(20.0))
            .push(Button::new("Increment").style(ButtonStyle::Primary).on_click_id("inc"))
            .push(Text::new("Extra"))
            .padding(24.0)
            .width_fill();
        let remount = app.reconcile_and_render(expanded, constraints);
        assert!(app.last_reconcile_stats().remounted);
        assert_eq!(remount.nodes_repainted, 5);
    }
}
