use super::render::FrameRequest;
use super::{wake, ApplicationHandler, KeyMods, ManagedApp, UiEvent, View};
use crate::{host, input, platform::clipboard::SystemClipboard};
use astra::text_input::TextInputEvent;
use std::sync::Arc;
use winit::event::{ElementState, Ime, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{CursorIcon, Window, WindowId};

impl<V: View, B: FnMut() -> V> ManagedApp<B> {
    fn attach_renderer(&mut self, window: Arc<Window>) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.backend = Some(
                self.renderer_factory
                    .create(window)
                    .expect("Astra could not initialize the window renderer"),
            );
        }
        #[cfg(target_arch = "wasm32")]
        {
            let pending = self.pending_renderer.clone();
            let renderer = self.renderer_factory.create_async(window.clone());
            wasm_bindgen_futures::spawn_local(async move {
                pending.replace(Some(renderer.await));
                window.request_redraw();
            });
        }
    }

    fn resize(&mut self, size: winit::dpi::PhysicalSize<u32>) {
        self.size = size.to_logical::<f32>(self.scale_factor).into();
        if size.width > 0 && size.height > 0 {
            if let Some(backend) = &mut self.backend {
                backend.on_resize(size.width, size.height);
            }
            self.draw(FrameRequest::Expose);
        }
    }

    fn cursor_icon(&mut self, icon: CursorIcon) {
        if icon != self.last_cursor_icon {
            self.last_cursor_icon = icon;
            if let Some(window) = &self.window {
                window.set_cursor(icon);
            }
        }
    }

    fn mouse(&mut self, state: ElementState, button: MouseButton) {
        let (x, y) = self.cursor;
        wake::set_cursor_pos(self.cursor);
        let secondary = button == MouseButton::Right
            || (cfg!(target_os = "macos")
                && button == MouseButton::Left
                && (self.modifiers.control_key() || self.modifiers.super_key()));
        if secondary
            && state == ElementState::Pressed
            && self.dispatch(UiEvent::PointerSecondary { x, y }).handled
        {
            return;
        }
        match (state, button) {
            (ElementState::Pressed, MouseButton::Left) => {
                self.dispatch(UiEvent::PointerDown { x, y });
            }
            (ElementState::Released, MouseButton::Left) => {
                self.dispatch(UiEvent::PointerUp);
            }
            (ElementState::Pressed, MouseButton::Middle) => {
                self.dispatch(UiEvent::PointerButtonDown {
                    x,
                    y,
                    button: astra::events::PointerButton::Middle,
                    click_count: 1,
                });
            }
            _ => {}
        }
    }

    pub(super) fn process_wake(&mut self) {
        self.rebuild_requested = true;
        #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
        if let Some(bridge) = &self.a11y {
            for request in bridge.take_actions() {
                let out = crate::a11y::dispatch_request(&mut self.astra, request);
                self.apply_outcome(&out, false);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.automation.has_server() {
            self.poll_devtools();
        }
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

impl<V: View, B: FnMut() -> V> ApplicationHandler for ManagedApp<B> {
    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        wake::consumed();
        self.process_wake();
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut spec = host::HostedWindowSpec::desktop(
            &self.config.title,
            self.config.width.into(),
            self.config.height.into(),
        )
        .with_unified_titlebar(self.config.vibrancy)
        .with_vibrancy(self.config.vibrancy)
        .with_initially_hidden(cfg!(all(
            feature = "accesskit",
            not(target_arch = "wasm32")
        )));
        spec.min_size = self.config.min_size.map(|(w, h)| (w.into(), h.into()));
        let window = host::create_hosted_window(event_loop, spec)
            .expect("Astra needs a window surface; check the display server");
        self.scale_factor = window.scale_factor();
        self.size = window
            .inner_size()
            .to_logical::<f32>(self.scale_factor)
            .into();
        self.attach_renderer(window.clone());
        #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
        {
            self.a11y = Some(crate::a11y::A11yBridge::new(
                event_loop,
                &window,
                self.config.title.clone(),
            ));
            window.set_visible(true);
        }
        self.window = Some(window);
        self.astra.clipboard = Box::new(SystemClipboard::new());
        self.occluded = false;
        event_loop.set_control_flow(ControlFlow::Wait);
        if !self.initialized {
            self.plugins.init_all();
            self.initialized = true;
            if !self.astra.text_engine.has_fonts() {
                eprintln!("Astra: no usable fonts found. Install a system sans font or supply AppConfig::font(FontStyle::Sans, bytes, None).");
            }
        }
        self.draw(FrameRequest::Expose);
    }

    #[cfg(target_os = "android")]
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.backend = None;
        self.window = None;
        self.last_ime_rect = None;
        #[cfg(feature = "accesskit")]
        {
            self.a11y = None;
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.plugins.shutdown_all();
            event_loop.exit();
            return;
        }
        if self.plugins.dispatch_window_event(&event) {
            return;
        }
        #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
        if let (Some(bridge), Some(window)) = (&mut self.a11y, &self.window) {
            bridge.process_event(window, &event);
        }
        match event {
            WindowEvent::Focused(focused) => {
                self.astra.set_window_focused(focused);
                if !focused {
                    self.modifiers = Default::default();
                }
                self.draw(FrameRequest::Refresh);
            }
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                if !hidden {
                    self.draw(FrameRequest::Expose);
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                if let Some(window) = &self.window {
                    self.resize(window.inner_size());
                }
            }
            WindowEvent::Resized(size) => self.resize(size),
            WindowEvent::CursorLeft { .. } => {
                self.cursor_icon(CursorIcon::Default);
                if self.astra.clear_hover() {
                    self.draw(FrameRequest::Refresh);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = position.to_logical::<f32>(self.scale_factor).into();
                self.cursor = (x, y);
                self.dispatch(UiEvent::PointerMove { x, y });
                self.cursor_icon(input::cursor_icon(self.astra.cursor_at(x, y)));
            }
            WindowEvent::MouseInput { state, button, .. } => self.mouse(state, button),
            WindowEvent::Touch(touch) => {
                let (x, y) = touch.location.to_logical::<f32>(self.scale_factor).into();
                let id = touch.id;
                self.cursor = (x, y);
                self.dispatch(match touch.phase {
                    TouchPhase::Started => UiEvent::TouchDown { id, x, y },
                    TouchPhase::Moved => UiEvent::TouchMove { id, x, y },
                    TouchPhase::Ended => UiEvent::TouchUp { id, x, y },
                    TouchPhase::Cancelled => UiEvent::TouchCancel { id },
                });
            }
            WindowEvent::ModifiersChanged(mods) => self.modifiers = mods.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let mods = KeyMods {
                    primary: if cfg!(target_os = "macos") {
                        self.modifiers.super_key()
                    } else {
                        self.modifiers.control_key()
                    },
                    shift: self.modifiers.shift_key(),
                    alt: self.modifiers.alt_key(),
                };
                if let Some(key) = input::key_name(&event.logical_key, event.text.as_deref(), mods)
                {
                    self.dispatch(UiEvent::KeyDown { key, mods });
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.dispatch(UiEvent::Text(TextInputEvent::ImeCommit(text)));
            }
            WindowEvent::Ime(Ime::Preedit(text, _)) => {
                self.dispatch(UiEvent::Text(TextInputEvent::ImePreedit(
                    (!text.is_empty()).then_some(text),
                )));
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let (x, y) = self.cursor;
                let (dx, dy) = input::scroll_delta(delta, self.scale_factor);
                self.dispatch(UiEvent::Scroll {
                    x,
                    y,
                    dx,
                    dy,
                    phase: input::scroll_phase(phase),
                });
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_arch = "wasm32")]
                if let Some(renderer) = self.pending_renderer.take() {
                    self.backend =
                        Some(renderer.expect(
                            "WebGPU initialization failed; use a browser with WebGPU enabled",
                        ));
                }
                let request = if self.animating || self.rebuild_requested {
                    FrameRequest::Rebuild
                } else if self.astra.has_pending_hover_frame() {
                    FrameRequest::Refresh
                } else {
                    FrameRequest::Expose
                };
                self.rebuild_requested = false;
                self.draw(request);
            }
            _ => {}
        }
    }
}
