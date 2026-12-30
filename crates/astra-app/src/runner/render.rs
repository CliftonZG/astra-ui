//! Reconcile model changes, refresh interaction state and present changed frames.

use super::{FrameContext, ManagedApp, UiEvent, View};
use crate::{wake, FontStyle};
use astra::events::EventOutcome;
use astra::prelude::{paint_animation_phase, set_paint_animation_phase};
use astra_render::Rect;
use astra_style_layout::Constraints;
use astra_widgets::{clear_click_handlers, invoke_click_handler, is_slider_action};
use web_time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameRequest {
    /// Input changed retained state, such as keyboard focus.
    Refresh,
    /// Model data changed; compare a fresh view with the retained tree.
    Rebuild,
    /// A new or resized swapchain needs an image even when the tree is unchanged.
    Expose,
}

impl<V: View, B: FnMut() -> V> ManagedApp<B> {
    pub(super) fn is_idle(&self) -> bool {
        self.occluded
            || self.size.0 <= 0.
            || self.size.1 <= 0.
            || self
                .window
                .as_ref()
                .and_then(|w| w.is_minimized())
                .unwrap_or(false)
    }

    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(super) fn render_now(&mut self) {
        self.draw(FrameRequest::Rebuild);
    }

    pub(super) fn draw(&mut self, request: FrameRequest) {
        if self.is_idle() || self.backend.is_none() {
            return;
        }
        let started = Instant::now();
        let (width, height) = self.size;
        let bounds = Constraints {
            max_width: width,
            max_height: height,
        };
        let now = self.started.elapsed().as_secs_f32();
        wake::set_frame_time(now);
        wake::set_window_size(self.size);
        wake::set_cursor_pos(self.cursor);
        set_paint_animation_phase(now, paint_animation_phase().1);
        let first_frame = self.astra.widgets.root().is_none();
        if request != FrameRequest::Refresh || first_frame {
            clear_click_handlers();
            let view = (self.build)();
            self.animating = wake::take_want_frame();
            // Apply a theme requested by the builder to this very frame.
            if let Some(theme) = wake::take_pending_theme() {
                self.astra.set_theme(theme);
            }
            self.astra.reconcile_and_render(view, bounds);
        } else {
            self.astra.refresh(bounds);
        }
        self.sync_window_state();
        let dirty = self.astra.last_damage_rect();
        let expose = request == FrameRequest::Expose;
        // Uploaded textures may be visible outside the dirty nodes' bounds.
        let full = first_frame || expose || astra_render::has_pending_uploads();
        if full || dirty.is_some() {
            let Some(backend) = self.backend.as_mut() else {
                return;
            };
            backend.set_effect_quality(self.config.effect_quality);
            if self.config.vibrancy {
                backend.set_clear_color(0., 0., 0., 0.);
            } else {
                let bg = self.astra.theme.background;
                backend.set_clear_color(bg.r.into(), bg.g.into(), bg.b.into(), 1.);
            }
            let viewport = Rect::new(0., 0., width, height);
            let damage = dirty.filter(|rect| !full && *rect != viewport);
            let (display_list, text_engine) = self.astra.frame_parts();
            backend.render_frame(FrameContext {
                display_list,
                width,
                height,
                scale_factor: self.scale_factor as f32,
                default_style: FontStyle::Sans,
                text_engine,
                damage,
            });
            self.last_frame_ms = started.elapsed().as_secs_f64() * 1000.;
        }
        if self.animating || self.astra.has_pending_hover_frame() {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn sync_window_state(&mut self) {
        #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
        if let Some(a11y) = self.a11y.as_mut() {
            a11y.sync_if_active(
                &self.astra.semantics,
                &self.config.title,
                self.astra.accessibility_focus(),
            );
        }
        let ime_rect = self.astra.focused_ime_cursor_rect();
        if ime_rect == self.last_ime_rect {
            return;
        }
        self.last_ime_rect = ime_rect;
        if let (Some(window), Some(r)) = (self.window.as_ref(), ime_rect) {
            window.set_ime_cursor_area(
                winit::dpi::LogicalPosition::new(r.x, r.y),
                winit::dpi::LogicalSize::new(r.width.max(1.), r.height.max(1.)),
            );
        }
    }

    pub(super) fn dispatch(&mut self, event: UiEvent) -> EventOutcome {
        let may_change_model = match &event {
            UiEvent::KeyDown { key, .. } => {
                self.astra.focused_ime_cursor_rect().is_some() && key != "Tab"
            }
            UiEvent::PointerMove { .. } | UiEvent::PointerUp => self.astra.is_dragging_canvas(),
            UiEvent::PointerDown { .. } | UiEvent::PointerButtonDown { .. } => false,
            _ => true,
        };
        let out = self.astra.dispatch_event(event);
        self.apply_outcome(&out, may_change_model || self.astra.is_dragging_canvas());
        out
    }

    pub(super) fn apply_outcome(&mut self, out: &EventOutcome, may_change_model: bool) {
        let action = out.action.as_deref();
        let invoked = action.is_some_and(invoke_click_handler);
        if invoked || out.needs_redraw {
            let rebuild = invoked || may_change_model || action.is_some_and(is_slider_action);
            self.draw(if rebuild {
                FrameRequest::Rebuild
            } else {
                FrameRequest::Refresh
            });
        }
    }
}
