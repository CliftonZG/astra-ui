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

pub mod events;
pub mod hit_test;
pub mod measure;
pub mod painter;
pub mod reconcile;
pub mod scroll;
pub mod text_input;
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
    Constraints, FlexDirection, LayoutNode, LayoutTree, SelectorState, StyleSheet, StyleTree,
    ThemeTokens,
};
use astra_text::{FontStyle, TextEngine};
use astra_widgets::{EditableTextState, ScrollPhase, ScrollState2D, View, ViewNode, WidgetTree};
use hit_test::HitTestTree;
use measure::measure_view_node_with_engine;
use painter::{paint_view_node, PaintContext, PaintFlags};
use reconcile::{
    build_style, collect_nodes, diff_same_topology, semantics_role_for, PrebuiltView,
    ReconcileStats,
};
use std::collections::BTreeMap;
use text_input::{apply_text_event, byte_index_at_x, TextInputEvent};

/// Convenience re-exports for building Astra UI applications.
pub mod prelude {
    pub use crate::events::{EventOutcome, KeyMods, MemoryClipboard, UiEvent};
    pub use crate::hit_test::{HitTarget, HitTestTree};
    pub use crate::reconcile::{NodePatch, ReconcileStats};
    pub use crate::scroll::{
        lazy_column, lazy_row, scroll_view, LazyColumn, LazyRow, ScrollSpec, ScrollView,
    };
    pub use crate::text_input::TextInputEvent;
    pub use crate::ui::{
        box_view, button, checkbox, container, divider, dot, hstack, icon, progress_bar, slider,
        spacer, switch, text, vertical_divider, vstack, zstack, Container, Divider, Dot, Icon,
        Spacer,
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
        PieArc, PieChartModel, PieSlice, ProgressBar, RadioGroup, Scaffold, ScrollAxis,
        ScrollPhase, ScrollState2D, ScrollThumbMetrics, ScrollbarStyle, ScrollbarVisibility,
        SegmentedControl, Shortcut, ShortcutRegistry, Slider, SnackbarHost, SparklineModel, Switch, TabRow, Text,
        TooltipState, VStack, ValidationState, View, ViewExt, VirtualListModel, ZStack,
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
    pub text_engine: TextEngine,
    pub text_states: BTreeMap<u64, EditableTextState>,
    pub scroll_states: BTreeMap<u64, ScrollState2D>,
    pub shortcuts: astra_widgets::ShortcutRegistry<String>,
    pub clipboard: Box<dyn astra_platform::ClipboardPort>,
    dragging_text_id: Option<u64>,
    nodes: BTreeMap<u64, ViewNode>,
    last_rects: BTreeMap<u64, Rect>,
    last_display_list: DisplayList,
    last_reconcile: ReconcileStats,
    last_damage_rect: Option<Rect>,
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
            text_engine: TextEngine::new(),
            text_states: BTreeMap::new(),
            scroll_states: BTreeMap::new(),
            shortcuts: astra_widgets::ShortcutRegistry::new(),
            clipboard: Box::new(events::MemoryClipboard::default()),
            dragging_text_id: None,
            nodes: BTreeMap::new(),
            last_rects: BTreeMap::new(),
            last_display_list: DisplayList::new(),
            last_reconcile: ReconcileStats::default(),
            last_damage_rect: None,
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
                let (iw, ih) = measure_view_node_with_engine(node, &mut self.text_engine);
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

    /// Returns the union damage rectangle of nodes repainted during the most recent frame.
    #[must_use]
    pub fn last_damage_rect(&self) -> Option<Rect> {
        self.last_damage_rect
    }

    /// Updates the active theme tokens and marks all retained nodes dirty for style and paint.
    pub fn set_theme(&mut self, theme: ThemeTokens) {
        self.theme = theme;
        for &id in self.nodes.keys() {
            self.styles.mark_dirty(id);
            self.render.mark_paint_dirty(id);
        }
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
        let nodes = &self.nodes;
        let styles = &self.styles;
        let theme = &self.theme;
        let text_states = &self.text_states;
        let scroll_states = &self.scroll_states;
        let text_engine = &mut self.text_engine;
        let paint_stats = self.render.rebuild_dirty_only(|id, rect| {
            if let Some(node) = nodes.get(&id) {
                paint_view_node(
                    node,
                    rect,
                    PaintContext {
                        style: styles.computed(id),
                        theme,
                        flags: PaintFlags { hovered: hovered == Some(id), focused: focused == Some(id) },
                        text_state: text_states.get(&id),
                        scroll_state: scroll_states.get(&id),
                        text_engine: Some(text_engine),
                    },
                )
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
        self.last_damage_rect = paint_stats.damage_rect;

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

    /// Dispatches a pointer scroll/trackpad gesture to the topmost scrollable container at `(x, y)`
    /// using [`ScrollState2D::scroll_axis_locked`]. Returns `true` only when the offset changed.
    pub fn handle_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, phase: ScrollPhase) -> bool {
        let Some(id) = self.hit_targets.scroll_target_at(x, y) else {
            return false;
        };
        let Some(spec) = self.nodes.get(&id).and_then(|n| n.label.as_deref()).and_then(scroll::ScrollSpec::decode) else {
            return false;
        };
        let state = self.scroll_states.entry(id).or_default();
        if phase == ScrollPhase::Started {
            state.begin_gesture();
        }
        let applied = state.scroll_axis_locked(dx, dy, spec.axis, spec.viewport_size(), spec.content_size());
        if matches!(phase, ScrollPhase::Ended | ScrollPhase::Cancelled) {
            state.end_gesture();
        }
        if applied.abs() > f32::EPSILON {
            self.render.mark_paint_dirty(id);
            true
        } else {
            false
        }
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

    /// Dispatches a primary click at `(x, y)`, updating focus and placing `TextField` caret.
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
        if let Some(fid) = self.hit_targets.focused_id() {
            if let (Some(node), Some(lr)) = (self.nodes.get(&fid), self.layout.rect(fid)) {
                if node.kind == "TextField" {
                    let fs = node.modifiers.font_size.unwrap_or(14.0).max(8.0);
                    let state = self.text_states.entry(fid).or_default();
                    let local_x = x - (lr.x + 10.0);
                    state.cursor = byte_index_at_x(&state.text, local_x, fs, FontStyle::Sans, &mut self.text_engine);
                    state.clear_selection();
                    self.render.mark_paint_dirty(fid);
                }
            }
        }
        outcome.action
    }

    /// Dispatches a [`TextInputEvent`] to the currently focused `TextField`, dirtying ONLY it.
    pub fn handle_text_event(&mut self, event: TextInputEvent) -> bool {
        let Some(fid) = self.hit_targets.focused_id() else {
            return false;
        };
        if self.nodes.get(&fid).is_none_or(|n| n.kind != "TextField") {
            return false;
        }
        let state = self.text_states.entry(fid).or_default();
        if apply_text_event(state, event) {
            self.render.mark_paint_dirty(fid);
            return true;
        }
        false
    }

    /// Returns the live buffer text of a `TextField` node, if tracked.
    #[must_use]
    pub fn text_field_value(&self, id: u64) -> Option<&str> {
        self.text_states.get(&id).map(|s| s.text.as_str())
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

        let (iw, ih) = measure_view_node_with_engine(node, &mut self.text_engine);
        let mut layout_node = match node.kind.as_str() {
            "VStack" => LayoutNode::flex(node.id.0, FlexDirection::Column, node.spacing),
            "HStack" => LayoutNode::flex(node.id.0, FlexDirection::Row, node.spacing),
            "ZStack" | "Container" | "Box" => LayoutNode::stack(node.id.0),
            _ => LayoutNode::leaf(node.id.0, iw, ih),
        };
        layout_node = reconcile::apply_layout_modifiers(node, layout_node);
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
        if node.kind == "TextField" {
            self.text_states.entry(node.id.0).or_default();
        }
        self.nodes.insert(node.id.0, node.clone());
        for child in &node.children {
            self.lower_view_node(child, Some(node.id.0));
        }
    }
}

#[cfg(test)]
mod tests;
