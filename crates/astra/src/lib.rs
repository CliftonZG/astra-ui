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

#[cfg(feature = "hot-reload")]
extern crate self as astra;

pub mod layout;
pub mod paint;
pub mod runtime;
pub mod text;
pub mod ui_widgets;

pub(crate) use layout::{dock_geometry, scroll_geometry, scroll_runtime, split};
pub use layout::{lazy, measure, mount, reconcile, scroll};
pub(crate) use paint::shadow;
pub use paint::{overlays, painter};
pub(crate) use runtime::text_keymap;
pub use runtime::{events, hit_test, host, reactive_bind, resources};
pub mod recording;
pub mod testing;
pub use text::{text_input, text_layout};
pub use ui_widgets::{rich_text, rich_widgets, text_area, ui};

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
use astra_style_layout::{Constraints, LayoutTree, StyleSheet, StyleTree, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{EditableTextState, ScrollPhase, ScrollState2D, View, ViewNode, WidgetTree};
use hit_test::HitTestTree;
use measure::measure_view_node_with_env;
use overlays::OverlayStack;
use painter::{paint_view_node_with_scrollbar, PaintContext, PaintFlags};
use reactive_bind::ReactiveBindings;
use reconcile::{semantics_role_for, ReconcileStats};
use resources::ResourceEnv;
use std::collections::BTreeMap;
use text_input::{apply_text_event, field_cursor_at_x, TextInputEvent};

pub mod prelude;

/// Top-level coordinator driving Astra's incremental 7-stage frame pipeline.
pub struct AstraApp {
    pub runtime: ReactiveRuntime,
    pub root_scope: ScopeId,
    pub theme: ThemeTokens,
    pub stylesheet: StyleSheet,
    /// Per-host locale chain, layout direction, and reactive string catalog.
    pub resource_env: ResourceEnv,
    pub(crate) last_resource_key: (u64, u64),
    pub(crate) last_root_rtl: bool,
    #[cfg(feature = "hot-reload")]
    pub(crate) catalog_watchers: Vec<resources::CatalogWatcher>,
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
    named_fields: BTreeMap<String, u64>,
    pub scroll_states: BTreeMap<u64, ScrollState2D>,
    pub(crate) extent_caches: BTreeMap<u64, astra_widgets::ExtentCache>,
    retained_scrolls: BTreeMap<String, (f32, f32)>,
    scroll_gesture: bool,
    /// Visual style and visibility mode applied to interactive overlay scrollbars.
    pub scrollbar_style: astra_widgets::ScrollbarStyle,
    pub(crate) hovered_scrollbar: Option<u64>,
    pub(crate) dragging_scrollbar: Option<layout::scroll::ScrollbarDrag>,
    pub(crate) clock_secs: f64,
    pub shortcuts: astra_widgets::ShortcutRegistry<String>,
    pub clipboard: Box<dyn astra_platform::ClipboardPort>,
    pub overlays: OverlayStack,
    pub(crate) overlay_hit_targets: Vec<overlays::OverlayHitTarget>,
    pub(crate) overlay_focused_idx: Option<usize>,
    pub reactive_bindings: ReactiveBindings,
    dragging_text_id: Option<u64>,
    pub(crate) dragging_split_id: Option<u64>,
    /// Pointer start `(x, y)` and pre-drag ratio captured when a divider drag begins.
    pub(crate) split_drag_origin: Option<(f32, f32, f32)>,
    /// Tab-drag capture (mirrors `dragging_split_id`); `None` when idle.
    pub(crate) dragging_tab: Option<layout::dock_input::DragTab>,
    /// Typed per-node runtime state for interactive controls (single source of truth).
    pub(crate) control_states: runtime::id_map::IdMap<astra_widgets::ControlState>,
    /// App-owned callback bus for isolated per-app click, slider, and text closures.
    pub callbacks: astra_widgets::CallbackBus,
    /// App-owned custom `Canvas` draw callbacks (drained from staging on mount, zero global bleed).
    pub(crate) canvas_painters: ui_widgets::canvas_paint::CanvasPainterMap,
    /// Active pointer scrub capture for `RangeSlider`, `Knob`, or `DragValue`.
    pub(crate) dragging_control: Option<runtime::control_input::ControlDrag>,
    /// Tracks whether `Shift` is held for fine-precision drag scrubbing (`0.2x`).
    pub(crate) shift_held: bool,
    pub(crate) nodes: runtime::id_map::IdMap<ViewNode>,
    pub(crate) last_rects: runtime::rect_map::RectMap,
    pub(crate) scratch_rects: runtime::rect_map::RectMap,
    last_display_list: DisplayList,
    last_viewport: Option<Rect>,
    last_semantics_focus: Option<u64>,
    compose_dirty: bool,
    pub(crate) has_scroll_views: bool,
    pub(crate) scroll_dirty: bool,
    pub(crate) scroll_physics: astra_widgets::ScrollPhysics,
    window_focused: bool,
    layout_debug: bool,
    pub(crate) last_reconcile: ReconcileStats,
    last_damage_rect: Option<Rect>,
    frame_index: u64,
}

impl AstraApp {
    /// Creates a new Astra application coordinator with the given theme and stylesheet.
    #[must_use]
    pub fn new(theme: ThemeTokens, stylesheet: StyleSheet) -> Self {
        Self::with_text_engine(theme, stylesheet, TextEngine::new())
    }

    /// Creates a new Astra application coordinator with an explicit [`TextEngine`]
    /// (e.g. [`TextEngine::empty()`] populated via `register_font_file` to skip scanning all OS fonts).
    #[must_use]
    pub fn with_text_engine(
        theme: ThemeTokens,
        stylesheet: StyleSheet,
        text_engine: TextEngine,
    ) -> Self {
        let runtime = ReactiveRuntime::new();
        let root_scope = runtime.create_scope(None);
        let resource_env = ResourceEnv::default();
        let last_root_rtl = resource_env.is_rtl();
        Self {
            runtime,
            root_scope,
            theme,
            stylesheet,
            last_resource_key: resource_env.cache_key(),
            last_root_rtl,
            resource_env,
            #[cfg(feature = "hot-reload")]
            catalog_watchers: Vec::new(),
            widgets: WidgetTree::new(),
            styles: StyleTree::new(),
            layout: LayoutTree::new(),
            render: RenderTree::new(),
            resources: ResourcePool::new(),
            semantics: SemanticsTree::new(),
            devtools: DevToolsInspector::new(),
            backend: HeadlessBackend::default(),
            hit_targets: HitTestTree::new(),
            text_engine,
            text_states: BTreeMap::new(),
            named_fields: BTreeMap::new(),
            scroll_states: BTreeMap::new(),
            extent_caches: BTreeMap::new(),
            retained_scrolls: BTreeMap::new(),
            scroll_gesture: false,
            scrollbar_style: astra_widgets::ScrollbarStyle::default(),
            hovered_scrollbar: None,
            dragging_scrollbar: None,
            clock_secs: 0.0,
            shortcuts: astra_widgets::ShortcutRegistry::new(),
            clipboard: Box::new(events::MemoryClipboard::default()),
            overlays: OverlayStack::new(),
            overlay_hit_targets: Vec::new(),
            overlay_focused_idx: None,
            reactive_bindings: ReactiveBindings::new(),
            dragging_text_id: None,
            dragging_split_id: None,
            split_drag_origin: None,
            dragging_tab: None,
            control_states: runtime::id_map::IdMap::default(),
            callbacks: astra_widgets::CallbackBus::new(),
            canvas_painters: std::collections::HashMap::new(),
            dragging_control: None,
            shift_held: false,
            nodes: runtime::id_map::IdMap::default(),
            last_rects: runtime::rect_map::RectMap::new(),
            scratch_rects: runtime::rect_map::RectMap::new(),
            last_display_list: DisplayList::new(),
            last_viewport: None,
            last_semantics_focus: None,
            compose_dirty: true,
            has_scroll_views: false,
            scroll_dirty: false,
            scroll_physics: astra_widgets::ScrollPhysics::Clamp,
            window_focused: true,
            layout_debug: paint::layout_debug::env_enabled(),
            last_reconcile: ReconcileStats::default(),
            last_damage_rect: None,
            frame_index: 0,
        }
    }

    /// Discard the mounted view and all transient UI state while keeping the
    /// loaded fonts, shaping cache, and glyph atlas warm. Use this for repeated
    /// standalone renders that do not need retained editing or scroll state.
    pub fn reset(&mut self, theme: ThemeTokens, stylesheet: StyleSheet) {
        let runtime = ReactiveRuntime::new();
        self.root_scope = runtime.create_scope(None);
        self.runtime = runtime;
        self.theme = theme;
        self.stylesheet = stylesheet;
        self.widgets = WidgetTree::new();
        self.styles = StyleTree::new();
        self.layout = LayoutTree::new();
        let root_rtl = self.resource_env.is_rtl();
        self.layout.set_rtl(root_rtl);
        self.last_root_rtl = root_rtl;
        self.last_resource_key = self.resource_env.cache_key();
        self.render = RenderTree::new();
        self.resources = ResourcePool::new();
        self.semantics = SemanticsTree::new();
        self.devtools = DevToolsInspector::new();
        self.backend = HeadlessBackend::default();
        self.hit_targets = HitTestTree::new();
        self.text_states.clear();
        self.named_fields.clear();
        self.scroll_states.clear();
        self.retained_scrolls.clear();
        self.scroll_gesture = false;
        self.hovered_scrollbar = None;
        self.dragging_scrollbar = None;
        self.shortcuts = astra_widgets::ShortcutRegistry::new();
        self.overlays = OverlayStack::new();
        self.overlay_hit_targets.clear();
        self.overlay_focused_idx = None;
        self.reactive_bindings = ReactiveBindings::new();
        self.dragging_text_id = None;
        self.dragging_split_id = None;
        self.split_drag_origin = None;
        self.dragging_tab = None;
        self.nodes.clear();
        self.last_rects.clear();
        self.scratch_rects.clear();
        self.scroll_dirty = false;
        self.last_display_list = DisplayList::new();
        self.last_reconcile = ReconcileStats::default();
        self.last_damage_rect = None;
        self.frame_index = 0;
    }

    /// Mounts a declarative root [`View`], lowers it into style/layout/render/semantics trees,
    /// and executes one frame. Fields with a unique `field_id` retain their editing
    /// state and focus when moved. Removing a field drops its state.
    ///
    /// # Panics
    /// Panics if two mounted text inputs share a `field_id`.
    pub fn mount_and_render(&mut self, view: impl View, constraints: Constraints) -> FrameProfile {
        let mut next_id = 1;
        self.mount_view_node(view.into_node(&mut next_id), constraints)
    }

    /// Render pending edits to the mounted view. Returns `None` before the first mount.
    pub fn refresh(&mut self, constraints: Constraints) -> Option<FrameProfile> {
        let root_id = self.widgets.root()?.id.0;
        Some(self.render_frame(root_id, constraints))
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

    /// Evaluates registered [`ReactiveBindings`] and patches only nodes whose label changed
    /// in place, marking only those nodes layout- and paint-dirty with zero remounts.
    pub fn sync_reactive_bindings(&mut self) -> usize {
        let updates = self.reactive_bindings.poll_changed();
        let mut applied = 0;
        for (id, new_label) in updates {
            let Some(node) = self.nodes.get_mut(&id) else {
                continue;
            };
            if node.label.as_deref() == Some(new_label.as_str()) {
                continue;
            }
            node.label = Some(new_label.clone().into());
            let is_rtl = self.layout.effective_rtl(id);
            let (iw, ih) =
                measure_view_node_with_env(node, &mut self.text_engine, &self.resource_env, is_rtl);
            self.layout.set_intrinsic_size(id, iw, ih);
            let prev_bounds = self.semantics.get(id).and_then(|s| s.bounds);
            self.semantics.upsert(SemanticsNode {
                id,
                role: semantics_role_for(&node.kind),
                label: new_label,
                state: SemanticsState::default(),
                children: node.children.iter().map(|c| c.id.0).collect(),
                bounds: prev_bounds,
            });
            self.render.mark_paint_dirty(id);
            applied += 1;
        }
        applied
    }

    /// Updates the active theme tokens and marks all retained nodes dirty for style and paint.
    pub fn set_theme(&mut self, theme: ThemeTokens) {
        self.theme = theme;
        for &id in self.nodes.keys() {
            self.styles.mark_dirty(id);
            self.render.mark_paint_dirty(id);
        }
    }

    /// Toggles the opt-in layout debug overlay (bounding boxes + red overflow highlights).
    pub fn set_layout_debug(&mut self, enabled: bool) {
        if self.layout_debug != enabled {
            self.layout_debug = enabled;
            self.compose_dirty = true;
        }
    }

    /// Executes the incremental Style -> Layout -> SyncBounds -> Paint -> Composite -> Present pass.
    pub fn render_frame(&mut self, root_id: u64, constraints: Constraints) -> FrameProfile {
        self.frame_index += 1;
        self.apply_pending_field_writes();
        self.sync_resource_env();
        let style_stats = self.styles.recalculate_dirty(&self.theme, &self.stylesheet);
        let layout_stats = self.layout.compute_layout(root_id, constraints);

        let was_dirty_compose = self.compose_dirty;
        self.compose_dirty = false;
        let pending_scrolls = astra_widgets::take_pending_scrolls();
        let has_pending_scrolls = !pending_scrolls.is_empty();
        let scroll_dirty = std::mem::take(&mut self.scroll_dirty);
        let geometry_dirty =
            layout_stats.recomputed > 0 || was_dirty_compose || has_pending_scrolls;
        // Measure first, then apply programmatic scrolls: a request to scroll to the end of
        // content that grew this frame must clamp against the new extent, not last frame's.
        if self.has_scroll_views && (geometry_dirty || scroll_dirty) {
            if geometry_dirty {
                self.measure_scroll_content();
            }
            for (name, x, y) in pending_scrolls {
                self.set_scroll_offset(&name, x, y);
            }
            self.scroll_dirty = false;
        }
        if geometry_dirty || scroll_dirty {
            self.sync_scroll_geometry(was_dirty_compose);
        }

        // Keep accessibility focus synchronized in O(1) when focus changes; bounds are updated
        // incrementally inside `sync_scroll_geometry`.
        let focused_id = self.hit_targets.focused_id();
        if focused_id != self.last_semantics_focus || was_dirty_compose {
            self.last_semantics_focus = focused_id;
            self.semantics.set_focused(focused_id);
        }

        let hovered = self.hit_targets.hovered_id();
        let focused = self.hit_targets.focused_id();
        let focus_visible = self.hit_targets.focus_visible();
        let window_focused = self.window_focused;
        let nodes = &self.nodes;
        let styles = &self.styles;
        let layout = &self.layout;
        let theme = &self.theme;
        let resource_env = &self.resource_env;
        let text_states = &self.text_states;
        let scroll_states = &self.scroll_states;
        let scrollbar_style = &self.scrollbar_style;
        let hovered_sb = self.hovered_scrollbar;
        let active_sb = self.dragging_scrollbar.map(|d| d.node_id);
        let clock_secs = self.clock_secs;
        let text_engine = &mut self.text_engine;
        let viewport = Rect::new(0.0, 0.0, constraints.max_width, constraints.max_height);
        let canvas_painters = &self.canvas_painters;
        let paint_stats = self.render.rebuild_dirty_only(|id, rect| {
            // Skip shaping/painting nodes completely outside the viewport; any scroll or resize
            // that brings them on-screen updates their bounds and marks them dirty again.
            if rect.y + rect.height < 0.0
                || rect.y > viewport.height
                || rect.x + rect.width < 0.0
                || rect.x > viewport.width
            {
                return DisplayList::new();
            }
            if let Some(node) = nodes.get(&id) {
                let is_rtl = layout.effective_rtl(id);
                paint_view_node_with_scrollbar(
                    node,
                    rect,
                    PaintContext {
                        style: styles.computed(id),
                        theme,
                        flags: PaintFlags {
                            hovered: hovered == Some(id) && window_focused,
                            focused: focused == Some(id) && window_focused,
                            focus_visible: focused == Some(id) && focus_visible && window_focused,
                        },
                        text_state: text_states.get(&id),
                        scroll_state: scroll_states.get(&id),
                        text_engine: Some(text_engine),
                        resource_env: Some(resource_env),
                        is_rtl,
                    },
                    Some(scroll::ScrollbarPaintState {
                        style: scrollbar_style,
                        hovered: hovered_sb == Some(id),
                        active: active_sb == Some(id),
                        is_rtl,
                        now_secs: clock_secs,
                    }),
                    Some(canvas_painters),
                )
            } else {
                DisplayList::new()
            }
        });

        let can_reuse_composed = !was_dirty_compose
            && layout_stats.recomputed == 0
            && paint_stats.repainted == 0
            && self.overlays.is_empty()
            && self.last_viewport == Some(viewport)
            && !self.last_display_list.commands.is_empty();

        if can_reuse_composed {
            self.overlay_hit_targets.clear();
            self.overlay_focused_idx = None;
            self.backend.begin_frame();
            self.backend.submit_display_list(&self.last_display_list);
            self.backend.present();
        } else {
            let mut composed = self.render.compose(viewport);
            if !self.overlays.is_empty() {
                crate::paint::overlay_render::compose_overlays(
                    &self.overlays,
                    viewport,
                    &self.theme,
                    &self.resource_env,
                    &mut self.text_engine,
                    self.overlay_focused_idx,
                    &mut self.overlay_hit_targets,
                    &mut composed,
                );
            } else {
                self.overlay_hit_targets.clear();
                self.overlay_focused_idx = None;
            }
            painter::compose_open_dropdown_overlays(
                &self.nodes,
                &self.last_rects,
                viewport,
                &self.theme,
                &mut composed,
            );
            if self.layout_debug {
                paint::layout_debug::paint_layout_debug(
                    &self.nodes,
                    &self.last_rects,
                    viewport,
                    &mut composed,
                );
            }
            self.backend.begin_frame();
            self.backend.submit_display_list(&composed);
            self.backend.present();
            self.last_display_list = composed;
            self.last_viewport = Some(viewport);
        }
        self.last_damage_rect = paint_stats.damage_rect;

        self.devtools.record_frame(
            self.frame_index,
            style_stats.recalculated,
            layout_stats.recomputed,
            paint_stats.repainted,
            paint_stats.reused,
            self.resources.estimated_bytes(),
        );
        // Publish named field values so click (and other) handlers can read live input they don't
        // own, e.g. a Send button reading the composer. Cheap: only named fields, once per frame.
        self.publish_field_snapshot();
        *self.devtools.last_frame().expect("frame recorded")
    }

    /// Dispatches a pointer scroll/trackpad gesture to the topmost scrollable container at `(x, y)`
    /// using [`ScrollState2D::scroll_axis_locked`]. Returns `true` only when the offset changed.
    pub fn handle_scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32, phase: ScrollPhase) -> bool {
        if phase == ScrollPhase::Started {
            self.scroll_gesture = true;
            for state in self.scroll_states.values_mut() {
                state.begin_gesture();
            }
        }
        let changed = self.scroll_at_point(x, y, dx, dy);
        if !self.scroll_gesture || matches!(phase, ScrollPhase::Ended | ScrollPhase::Cancelled) {
            self.end_scroll_gesture();
        }
        changed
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

    /// Clears pointer hover state (e.g. on `WindowEvent::CursorLeft`) and marks the previously
    /// hovered node paint-dirty so highlights never stick outside the window.
    pub fn clear_hover(&mut self) -> bool {
        if let Some(prev) = self.hit_targets.clear_hover() {
            self.render.mark_paint_dirty(prev);
            return true;
        }
        false
    }

    /// Dispatches a primary click at `(x, y)`, updating focus and placing `TextField` caret.
    /// Resolve an `on_right_click` action at `(x, y)` without moving focus (for context menus).
    pub fn pointer_right_click(&mut self, x: f32, y: f32) -> Option<String> {
        self.hit_targets.dispatch_right_click(x, y)
    }

    /// Registers a per-app custom [`Canvas`](astra_widgets::Canvas) draw callback owned directly
    /// by this [`AstraApp`] (no cross-window `thread_local!` bleed).
    pub fn register_canvas_painter(
        &mut self,
        name: impl Into<String>,
        paint: impl Fn(Rect, &mut DisplayList) + 'static,
    ) {
        self.canvas_painters
            .insert(name.into(), std::rc::Rc::new(paint));
    }

    /// Returns the typed [`astra_widgets::ControlState`] for `node_id`, if any.
    #[must_use]
    pub fn control_state(&self, node_id: u64) -> Option<&astra_widgets::ControlState> {
        self.control_states.get(&node_id)
    }

    pub fn pointer_click(&mut self, x: f32, y: f32) -> Option<String> {
        let was_focus_visible = self.hit_targets.focus_visible();
        let outcome = self.hit_targets.dispatch_click(x, y);
        if let Some((prev, next)) = outcome.focus_change {
            if let Some(id) = prev {
                self.render.mark_paint_dirty(id);
            }
            if let Some(id) = next {
                self.render.mark_paint_dirty(id);
            }
        } else if was_focus_visible && !self.hit_targets.focus_visible() {
            if let Some(id) = self.hit_targets.focused_id() {
                self.render.mark_paint_dirty(id);
            }
        }
        if let Some(fid) = self.hit_targets.focused_id() {
            if let (Some(node), Some(lr)) = (self.nodes.get(&fid), self.layout.rect(fid)) {
                if node.kind == "TextField" {
                    let host_rtl = self.layout.effective_rtl(fid);
                    let state = self.text_states.entry(fid).or_default();
                    state.cursor =
                        field_cursor_at_x(state, node, lr, x, host_rtl, &mut self.text_engine);
                    state.clear_selection();
                    self.render.mark_paint_dirty(fid);
                }
            }
            return self.handle_control_pointer_click(fid, x, y, outcome.action);
        }
        outcome.action
    }

    /// Dispatches a [`TextInputEvent`] to the currently focused `TextField` or `TextEditor`,
    /// dirtying ONLY it.
    pub fn handle_text_event(&mut self, event: TextInputEvent) -> bool {
        let Some(fid) = self.hit_targets.focused_id() else {
            return false;
        };
        if self
            .nodes
            .get(&fid)
            .is_none_or(|n| !matches!(n.kind.as_str(), "TextField" | "TextEditor" | "TextArea"))
        {
            return false;
        }
        let state = self.text_states.entry(fid).or_default();
        if apply_text_event(state, event) {
            self.render.mark_paint_dirty(fid);
            return true;
        }
        false
    }

    /// Returns the live buffer text of a `TextField` or `TextEditor` node, if tracked.
    #[must_use]
    pub fn text_field_value(&self, id: u64) -> Option<&str> {
        self.text_states.get(&id).map(|s| s.text.as_str())
    }

    /// Returns the logical viewport bounds of the currently focused text input so OS hosts
    /// can position IME candidate windows (`set_ime_cursor_area`) next to the active field.
    #[must_use]
    pub fn focused_ime_cursor_rect(&self) -> Option<Rect> {
        let fid = self.hit_targets.focused_id()?;
        let node = self.nodes.get(&fid)?;
        if !matches!(node.kind.as_str(), "TextField" | "TextEditor" | "TextArea") {
            return None;
        }
        self.last_rects
            .get(&fid)
            .copied()
            .filter(|r| r.width > 0.0 && r.height > 0.0)
    }

    /// Returns the composed [`DisplayList`] produced by the latest frame.
    #[must_use]
    pub fn display_list(&self) -> &DisplayList {
        &self.last_display_list
    }

    /// Whether a split-divider pointer drag is currently captured.
    ///
    /// Exposed for tests and tooling that verify drag-capture lifecycle (e.g. that it clears on
    /// unmount).
    #[must_use]
    pub fn is_dragging_split(&self) -> bool {
        self.dragging_split_id.is_some() || self.split_drag_origin.is_some()
    }

    /// Whether a tab pointer drag is currently captured. Exposed for drag-capture lifecycle tests.
    #[must_use]
    pub fn is_dragging_tab(&self) -> bool {
        self.dragging_tab.is_some()
    }

    /// Sets the default boundary physics applied to scroll views created in this host.
    pub fn set_scroll_physics(&mut self, physics: astra_widgets::ScrollPhysics) {
        self.scroll_physics = physics;
        for state in self.scroll_states.values_mut() {
            state.physics = physics;
        }
    }

    /// Updates OS window focus state so inactive windows hide carets, hover highlights, and focus
    /// rings while retaining the focused node id for when the window becomes key again.
    pub fn set_window_focused(&mut self, focused: bool) {
        if self.window_focused == focused {
            return;
        }
        self.window_focused = focused;
        if let Some(id) = self.hit_targets.focused_id() {
            self.render.mark_paint_dirty(id);
        }
        if let Some(id) = self.hit_targets.hovered_id() {
            self.render.mark_paint_dirty(id);
        }
    }

    /// Returns `true` when the hosting OS window is currently focused (key window).
    #[must_use]
    pub const fn is_window_focused(&self) -> bool {
        self.window_focused
    }
}

#[cfg(test)]
mod tests;
