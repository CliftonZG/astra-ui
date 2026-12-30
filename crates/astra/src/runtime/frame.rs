//! Incremental layout, painting and composition for a mounted view.

use crate::painter::{self, paint_view_node_with_scrollbar, PaintContext, PaintFlags};
use crate::{paint, scroll, AstraApp};
use astra_devtools::FrameProfile;
use astra_render::{DisplayList, Rect, RenderBackend};
use astra_style_layout::{Constraints, ThemeTokens};

impl AstraApp {
    /// Whether another repaint is needed to finish a hover transition in this host.
    pub fn has_pending_hover_frame(&self) -> bool {
        !self.hover_transitions.pending().is_empty()
    }

    /// Updates the active theme tokens and marks all retained nodes dirty for style and paint.
    pub fn set_theme(&mut self, theme: ThemeTokens) {
        if self.theme == theme {
            return;
        }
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
        self.sync_bound_fields();
        self.apply_pending_field_writes();
        self.sync_resource_env();
        let style_stats = self.styles.recalculate_dirty(&self.theme, &self.stylesheet);
        let layout_stats =
            self.layout
                .compute_layout_with_measure(root_id, constraints, |id, width| {
                    crate::measure::wrapped_height(
                        self.nodes.get(&id)?,
                        width,
                        &mut self.text_engine,
                        &self.resource_env,
                    )
                });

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

        let viewport = Rect::new(0.0, 0.0, constraints.max_width, constraints.max_height);
        let viewport_changed = self.last_viewport != Some(viewport);
        if let Some(previous) = self.last_viewport.filter(|area| *area != viewport) {
            for (id, rect) in self.last_rects.iter() {
                if previous.intersect(rect).is_none() && viewport.intersect(rect).is_some() {
                    self.render.mark_paint_dirty(id);
                }
            }
        }

        self.sync_modal_focus(was_dirty_compose);

        let hovered = self.hit_targets.hovered_id();
        let focused = self.hit_targets.focused_id();
        let focus_visible = self.hit_targets.focus_visible();
        let window_focused = self.window_focused && !self.had_modal;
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
        let canvas_painters = &self.canvas_painters;
        for &id in self.hover_transitions.pending() {
            self.render.mark_paint_dirty(id);
        }
        let paint_stats = self.hover_transitions.paint(|| {
            self.render.rebuild_dirty_only(|id, rect| {
                // Newly exposed nodes are invalidated above even when their bounds did not move.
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
                                focus_visible: focused == Some(id)
                                    && focus_visible
                                    && window_focused,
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
            })
        });

        let can_reuse_composed = !was_dirty_compose
            && layout_stats.recomputed == 0
            && paint_stats.repainted == 0
            && self.overlays.is_empty()
            && !self.had_overlays
            && !viewport_changed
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
        self.last_damage_rect = if was_dirty_compose
            || viewport_changed
            || self.had_overlays
            || !self.overlays.is_empty()
        {
            Some(viewport)
        } else {
            paint_stats.damage_rect
        };
        self.had_overlays = !self.overlays.is_empty();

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
        *self
            .devtools
            .last_frame()
            .expect("record_frame must retain the latest frame profile")
    }

    // Keep the selection for restoration, but hide the background caret and focus
    // ring and release pointer capture as soon as the modal becomes visible.
    fn sync_modal_focus(&mut self, tree_changed: bool) {
        let modal = self.overlays.has_modal();
        if modal != self.had_modal {
            self.had_modal = modal;
            if modal {
                self.interaction.clear_drags();
                self.dragging_scrollbar = None;
                self.clear_hover();
            }
            if let Some(id) = self.hit_targets.focused_id() {
                self.render.mark_paint_dirty(id);
            }
        }
        let focus = self.hit_targets.focused_id().filter(|_| !modal);
        if tree_changed || self.last_semantics_focus != focus {
            self.last_semantics_focus = focus;
            self.semantics.set_focused(focus);
        }
    }

    /// Native focus for the latest frame. Background focus is suspended behind a dialog.
    #[must_use]
    pub fn accessibility_focus(&self) -> Option<u64> {
        self.last_semantics_focus
    }

    /// Borrow the current display list and glyph cache together for a renderer submission.
    pub fn frame_parts(&mut self) -> (&DisplayList, &mut astra_text::TextEngine) {
        (&self.last_display_list, &mut self.text_engine)
    }
}
