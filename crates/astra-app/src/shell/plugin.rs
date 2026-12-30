//! Lightweight plugin lifecycle trait for `astra-app`, inspired by Tauri's `tauri-plugin`.
//!
//! Lets optional capabilities (devtools, hot-reload, tray/menu, analytics, custom themes)
//! attach cleanly to the application lifecycle without bloating `ManagedApp`.

use winit::event::WindowEvent;

/// Lifecycle hook trait implemented by optional `astra-app` plugins.
#[diagnostic::on_unimplemented(
    message = "`{Self}` must implement AstraPlugin",
    note = "provide a unique name() and implement the lifecycle hooks your plugin needs"
)]
pub trait AstraPlugin: 'static {
    /// Stable human-readable plugin name (used for logging and deduplication).
    fn name(&self) -> &'static str;

    /// Called once after the native window and `wgpu` backend are initialized.
    fn on_init(&mut self) {}

    /// Called for each incoming window event before or alongside app dispatch.
    ///
    /// Return `true` if the plugin consumed the event and the app should skip default handling.
    fn on_window_event(&mut self, _event: &WindowEvent) -> bool {
        false
    }

    /// Called once when the application is shutting down.
    fn on_shutdown(&mut self) {}
}

/// Ordered registry storing active [`AstraPlugin`] instances.
#[derive(Default)]
pub struct PluginRegistry {
    plugins: Vec<Box<dyn AstraPlugin>>,
}

impl PluginRegistry {
    /// Creates an empty plugin registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a plugin. Duplicate names are ignored so plugins stay idempotent.
    pub fn register(&mut self, plugin: impl AstraPlugin) -> bool {
        let name = plugin.name();
        if self.plugins.iter().any(|p| p.name() == name) {
            return false;
        }
        self.plugins.push(Box::new(plugin));
        true
    }

    /// Returns the number of registered plugins.
    #[must_use]
    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    /// Returns `true` if no plugins are registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    /// Invokes [`AstraPlugin::on_init`] on every registered plugin in registration order.
    pub fn init_all(&mut self) {
        for plugin in &mut self.plugins {
            plugin.on_init();
        }
    }

    /// Forwards `event` to registered plugins until one returns `true` (consumed).
    pub fn dispatch_window_event(&mut self, event: &WindowEvent) -> bool {
        for plugin in &mut self.plugins {
            if plugin.on_window_event(event) {
                return true;
            }
        }
        false
    }

    /// Invokes [`AstraPlugin::on_shutdown`] on every registered plugin in reverse order.
    pub fn shutdown_all(&mut self) {
        for plugin in self.plugins.iter_mut().rev() {
            plugin.on_shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct RecordingPlugin {
        name: &'static str,
        log: Rc<RefCell<Vec<String>>>,
        consume: bool,
    }

    impl AstraPlugin for RecordingPlugin {
        fn name(&self) -> &'static str {
            self.name
        }

        fn on_init(&mut self) {
            self.log.borrow_mut().push(format!("init:{}", self.name));
        }

        fn on_window_event(&mut self, _event: &WindowEvent) -> bool {
            self.log.borrow_mut().push(format!("event:{}", self.name));
            self.consume
        }

        fn on_shutdown(&mut self) {
            self.log
                .borrow_mut()
                .push(format!("shutdown:{}", self.name));
        }
    }

    #[test]
    fn plugin_registry_orders_init_reverse_shutdown_and_deduplicates() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut reg = PluginRegistry::new();

        assert!(reg.register(RecordingPlugin {
            name: "first",
            log: Rc::clone(&log),
            consume: false,
        }));
        assert!(!reg.register(RecordingPlugin {
            name: "first",
            log: Rc::clone(&log),
            consume: false,
        }));
        assert!(reg.register(RecordingPlugin {
            name: "second",
            log: Rc::clone(&log),
            consume: true,
        }));
        assert_eq!(reg.len(), 2);

        reg.init_all();
        assert!(reg.dispatch_window_event(&WindowEvent::Focused(true)));
        reg.shutdown_all();

        assert_eq!(
            *log.borrow(),
            vec![
                "init:first",
                "init:second",
                "event:first",
                "event:second",
                "shutdown:second",
                "shutdown:first",
            ]
        );
    }
}
