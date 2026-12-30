use super::*;

impl ApplicationHandler for StudioShellApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Astra UI — Native IDE Shell Example (Partial-Damage GPU)")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        self.scale_factor = window.scale_factor();
        let phys = window.inner_size();
        self.logical_size = (
            phys.width as f32 / self.scale_factor as f32,
            phys.height as f32 / self.scale_factor as f32,
        );
        let backend = WgpuBackend::new(Arc::clone(&window)).expect("init wgpu backend");
        self.window = Some(window);
        self.backend = Some(backend);
        self.mark_backdrop_all_dirty();
        self.request_redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let viewport = Rect::new(0.0, 0.0, self.logical_size.0, self.logical_size.1);
        if !self.window_focused
            || self.focus != FocusPane::Editor
            || !self
                .render_tree
                .is_node_visible(NODE_CARET_OVERLAY, viewport)
        {
            // Zero idle CPU wakeups when window is unfocused, caret isn't active, or caret is clipped out.
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if now >= self.next_blink {
            self.caret_visible = !self.caret_visible;
            self.next_blink = now + BLINK_INTERVAL;
            // Mark ONLY the tiny caret overlay node dirty!
            self.refresh_caret_overlay(false);
            self.request_redraw();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_blink));
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                self.refresh_caret_overlay(focused);
                self.request_redraw();
            }
            WindowEvent::Resized(size) => {
                if let Some(ref mut backend) = self.backend {
                    backend.on_resize(size.width, size.height);
                }
                self.logical_size = (
                    size.width as f32 / self.scale_factor as f32,
                    size.height as f32 / self.scale_factor as f32,
                );
                self.mark_backdrop_all_dirty();
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                if let Some(ref mut backend) = self.backend {
                    backend.set_scale_factor(scale_factor);
                }
                self.mark_backdrop_all_dirty();
                self.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_pos = (
                    position.x as f32 / self.scale_factor as f32,
                    position.y as f32 / self.scale_factor as f32,
                );
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * 28.0,
                    MouseScrollDelta::PixelDelta(pos) => -(pos.y as f32) / self.scale_factor as f32,
                };
                if self.cursor_pos.0 > self.logical_size.0 - 328.0 {
                    self.ai_scroll.scroll_by(dy, 500.0, 900.0);
                    self.render_tree.mark_paint_dirty(NODE_AI);
                } else {
                    self.editor_scroll.scroll_by(dy, 500.0, 1200.0);
                    self.render_tree.mark_paint_dirty(NODE_EDITOR);
                    self.refresh_caret_overlay(true);
                }
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let (x, y) = self.cursor_pos;
                if let Some(zone) = self
                    .hit_zones_by_node
                    .values()
                    .flat_map(|zones| zones.iter())
                    .rev()
                    .find(|z| {
                        x >= z.rect.x
                            && x <= z.rect.x + z.rect.width
                            && y >= z.rect.y
                            && y <= z.rect.y + z.rect.height
                    })
                    .cloned()
                {
                    match zone.action {
                        HitAction::ToggleTheme => {
                            self.dark_mode = !self.dark_mode;
                            self.mark_backdrop_all_dirty();
                        }
                        HitAction::ToggleDamageBox => {
                            self.show_damage_box = !self.show_damage_box;
                            self.render_tree.mark_paint_dirty(NODE_TOOLBAR);
                            self.refresh_caret_overlay(true);
                        }
                        HitAction::FocusEditor => {
                            self.focus = FocusPane::Editor;
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_AI);
                            self.refresh_caret_overlay(true);
                        }
                        HitAction::FocusAiPrompt => {
                            self.focus = FocusPane::AiPrompt;
                            self.render_tree.mark_paint_dirty(NODE_EDITOR);
                            self.render_tree.mark_paint_dirty(NODE_AI);
                            self.refresh_caret_overlay(false);
                        }
                        HitAction::Tab(id) => self.open_file(&id),
                        HitAction::TreeNode(id) => {
                            if self.tree.toggle_expand(&id) {
                                self.render_tree.mark_paint_dirty(NODE_EXPLORER);
                            } else {
                                self.open_file(&id);
                            }
                        }
                    }
                    self.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Named(NamedKey::Backspace) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.backspace();
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                self.ai_prompt.backspace();
                                self.render_tree.mark_paint_dirty(NODE_AI);
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowLeft) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) {
                            b.move_left();
                        }
                        // Caret movement alone uses partial overlay path unless line changed!
                        self.render_tree.mark_paint_dirty(NODE_STATUS);
                        self.refresh_caret_overlay(true);
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::ArrowRight) => {
                        if let Some(b) = self.buffers.get_mut(&self.active_file) {
                            b.move_right();
                        }
                        self.render_tree.mark_paint_dirty(NODE_STATUS);
                        self.refresh_caret_overlay(true);
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Enter) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.newline();
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                let msg = self.ai_prompt.text.trim().to_string();
                                if !msg.is_empty() {
                                    self.ai_messages.push((true, msg.clone()));
                                    self.ai_messages
                                        .push((false, format!("Astra received: \"{msg}\"")));
                                    self.ai_prompt.set_text("");
                                    self.render_tree.mark_paint_dirty(NODE_AI);
                                }
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Space) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    b.insert_char(' ');
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                self.ai_prompt.insert_char(' ');
                                self.render_tree.mark_paint_dirty(NODE_AI);
                            }
                        }
                        self.request_redraw();
                    }
                    Key::Character(ref s) => {
                        match self.focus {
                            FocusPane::Editor => {
                                if let Some(b) = self.buffers.get_mut(&self.active_file) {
                                    for ch in s.chars() {
                                        b.insert_char(ch);
                                    }
                                }
                                self.render_tree.mark_paint_dirty(NODE_EDITOR);
                                self.render_tree.mark_paint_dirty(NODE_STATUS);
                                self.refresh_caret_overlay(true);
                            }
                            FocusPane::AiPrompt => {
                                for ch in s.chars() {
                                    self.ai_prompt.insert_char(ch);
                                }
                                self.render_tree.mark_paint_dirty(NODE_AI);
                            }
                        }
                        self.request_redraw();
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }
}
