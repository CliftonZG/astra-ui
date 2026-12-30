//! One shared event loop, with a complete managed runner per window.

use crate::plugin::PluginRegistry;
use crate::windows::WindowManager;
use crate::{AppConfig, ManagedApp};
use astra_widgets::{clear_window_click_handlers, set_active_callback_window, View, ViewNode};
use std::collections::HashMap;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

type BoxedBuilder = Box<dyn FnMut() -> ViewNode>;

struct PendingWindow {
    label: String,
    config: AppConfig,
    build: BoxedBuilder,
}

#[derive(Default)]
struct MultiWindowRunner {
    pending: Vec<PendingWindow>,
    live: HashMap<WindowId, (String, ManagedApp<BoxedBuilder>)>,
    manager: WindowManager,
    plugins: PluginRegistry,
}

impl ApplicationHandler for MultiWindowRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.live.is_empty() {
            return;
        }
        for spec in self.pending.drain(..) {
            if !self
                .manager
                .register(spec.label.clone(), spec.config.clone())
            {
                continue;
            }
            set_active_callback_window(&spec.label);
            let mut app = ManagedApp::new(spec.config, spec.build);
            app.resumed(event_loop);
            if let Some(window) = &app.window {
                self.live.insert(window.id(), (spec.label, app));
            }
        }
        self.plugins.init_all();
    }

    fn user_event(&mut self, _: &ActiveEventLoop, (): ()) {
        crate::wake::consumed();
        for (label, app) in self.live.values_mut() {
            set_active_callback_window(label);
            app.process_wake();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            if let Some((label, _)) = self.live.remove(&id) {
                clear_window_click_handlers(&label);
                self.manager.close(&label);
            }
            if self.live.is_empty() {
                self.plugins.shutdown_all();
                event_loop.exit();
            }
            return;
        }
        let Some((label, app)) = self.live.get_mut(&id) else {
            return;
        };
        set_active_callback_window(label);
        if self.plugins.dispatch_window_event(&event) {
            return;
        }
        match event {
            WindowEvent::Focused(true) => {
                self.manager.set_focused(label);
            }
            WindowEvent::Occluded(hidden) => {
                self.manager.set_visible(label, !hidden);
            }
            _ => {}
        }
        app.window_event(event_loop, id, event);
    }
}

/// Builder for launching multiple named native GPU windows tracked by [`WindowManager`].
#[derive(Default)]
pub struct MultiWindowApp {
    pending: Vec<PendingWindow>,
    plugins: PluginRegistry,
}

impl MultiWindowApp {
    /// Creates an empty multi-window application builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a named window to be spawned when the event loop resumes.
    #[must_use]
    pub fn window<V: View>(
        mut self,
        label: impl Into<String>,
        config: AppConfig,
        mut build: impl FnMut() -> V + 'static,
    ) -> Self {
        self.pending.push(PendingWindow {
            label: label.into(),
            config,
            build: Box::new(move || build().into_node(&mut 1)),
        });
        self
    }

    /// Attaches a [`PluginRegistry`] whose lifecycle hooks run across all windows.
    #[must_use]
    pub fn with_plugins(mut self, plugins: PluginRegistry) -> Self {
        self.plugins = plugins;
        self
    }

    /// Starts the `winit` event loop, spawning all registered windows and exiting once the
    /// final window is closed.
    pub fn run(self) {
        let Some(first) = self.pending.first() else {
            return;
        };
        let event_loop = super::event_loop(&first.config);
        let runner = MultiWindowRunner {
            pending: self.pending,
            plugins: self.plugins,
            ..Default::default()
        };
        super::launch(event_loop, runner);
    }
}
