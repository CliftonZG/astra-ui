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
#[cfg(feature = "math")]
pub use ui_widgets::math;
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
use astra_platform::SemanticsTree;
use astra_reactive::{ReactiveRuntime, ScopeId};
use astra_render::{DisplayList, HeadlessBackend, Rect, RenderTree, ResourcePool};
use astra_style_layout::{Constraints, LayoutTree, StyleSheet, StyleTree, ThemeTokens};
use astra_text::TextEngine;
use astra_widgets::{EditableTextState, ScrollState2D, View, ViewNode, WidgetTree};
use hit_test::HitTestTree;
use measure::measure_layout_content;
use overlays::OverlayStack;
use reactive_bind::ReactiveBindings;
use reconcile::ReconcileStats;
use resources::ResourceEnv;
use std::collections::BTreeMap;
use text_input::{apply_text_event, TextInputEvent};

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
    field_bindings: ui_widgets::bindings::FieldBindings,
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
    pub os_services: astra_platform::OsServiceRegistry,
    pub overlays: OverlayStack,
    pub(crate) overlay_hit_targets: Vec<overlays::OverlayHitTarget>,
    pub(crate) overlay_focused_idx: Option<usize>,
    pub reactive_bindings: ReactiveBindings,
    /// Typed per-node runtime state for interactive controls (single source of truth).
    pub(crate) control_states: runtime::id_map::IdMap<astra_widgets::ControlState>,
    /// App-owned callback bus for isolated per-app click, slider, and text closures.
    pub callbacks: astra_widgets::CallbackBus,
    /// App-owned custom `Canvas` draw callbacks (drained from staging on mount, zero global bleed).
    pub(crate) canvas_painters: ui_widgets::canvas_paint::CanvasPainterMap,
    pub(crate) canvas_handlers: ui_widgets::canvas_paint::CanvasHandlerMap,
    /// Grouped transient drag & modifier interaction state.
    pub(crate) interaction: runtime::interaction::InteractionState,
    pub(crate) nodes: runtime::id_map::IdMap<ViewNode>,
    pub(crate) last_rects: runtime::rect_map::RectMap,
    pub(crate) scratch_rects: runtime::rect_map::RectMap,
    last_display_list: DisplayList,
    last_viewport: Option<Rect>,
    had_overlays: bool,
    had_modal: bool,
    hover_transitions: paint::hover_anim::HoverTransitions,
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
            field_bindings: Default::default(),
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
            os_services: astra_platform::OsServiceRegistry::with_default_host(),
            overlays: OverlayStack::new(),
            overlay_hit_targets: Vec::new(),
            overlay_focused_idx: None,
            reactive_bindings: ReactiveBindings::new(),
            control_states: runtime::id_map::IdMap::default(),
            callbacks: astra_widgets::CallbackBus::new(),
            canvas_painters: std::collections::HashMap::new(),
            canvas_handlers: Default::default(),
            interaction: runtime::interaction::InteractionState::default(),
            nodes: runtime::id_map::IdMap::default(),
            last_rects: runtime::rect_map::RectMap::new(),
            scratch_rects: runtime::rect_map::RectMap::new(),
            last_display_list: DisplayList::new(),
            last_viewport: None,
            had_overlays: false,
            had_modal: false,
            hover_transitions: Default::default(),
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
        self.field_bindings.clear();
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
        self.control_states.clear();
        self.callbacks.clear();
        self.canvas_painters.clear();
        self.canvas_handlers.clear();
        self.interaction.clear_drags();
        self.nodes.clear();
        self.last_rects.clear();
        self.scratch_rects.clear();
        self.scroll_dirty = false;
        self.last_display_list = DisplayList::new();
        self.last_viewport = None;
        self.had_overlays = false;
        self.had_modal = false;
        self.last_semantics_focus = None;
        self.hover_transitions = Default::default();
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

    /// Changed logical bounds for the last frame, including the full viewport when the
    /// composition, viewport or overlays changed. `None` means no paint was needed.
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
            node.label = Some(new_label.into());
            let is_rtl = self.layout.effective_rtl(id);
            let (iw, ih) =
                measure_layout_content(node, &mut self.text_engine, &self.resource_env, is_rtl);
            self.layout.set_intrinsic_size(id, iw, ih);
            let previous = self.semantics.get(id);
            self.semantics.upsert(reconcile::build_semantics(
                node,
                &self.resource_env,
                previous,
            ));
            self.sync_control_state(id);
            self.render.mark_paint_dirty(id);
            applied += 1;
        }
        applied
    }

    /// Dispatches a [`TextInputEvent`] to the currently focused `TextField` or `TextEditor`,
    /// dirtying ONLY it.
    pub fn handle_text_event(&mut self, event: TextInputEvent) -> bool {
        let Some(fid) = self.hit_targets.focused_id() else {
            return false;
        };
        if self.overlays.has_modal() || !self.node_enabled(fid) || !self.is_text_field_node(fid) {
            return false;
        }
        let state = self.text_states.entry(fid).or_default();
        if apply_text_event(state, event) {
            self.publish_field_edit(fid);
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
        if self.overlays.has_modal() || !self.node_enabled(fid) {
            return None;
        }
        let node = self.nodes.get(&fid)?;
        if !node.typed_kind().is_text_input() {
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
        self.interaction.is_dragging_split()
    }

    /// Whether a tab pointer drag is currently captured. Exposed for drag-capture lifecycle tests.
    #[must_use]
    pub fn is_dragging_tab(&self) -> bool {
        self.interaction.dragging_tab.is_some()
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
        if !focused {
            self.interaction.clear_drags();
            self.dragging_scrollbar = None;
            self.clear_hover();
        }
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
