//! Shared winit window lifecycle and OS observer setup for both `astra-app` and custom hosts.
//!
//! Eliminates divergence between `astra-app`'s managed runner and standalone shells such as
//! `agentm-studio-astra` by centralizing unified titlebar chrome, macOS vibrancy, IME setup,
//! and system appearance / fullscreen observers.

use astra_render_wgpu::{
    apply_unified_titlebar, install_fullscreen_transition_observer, install_macos_vibrancy,
    install_system_theme_observer,
};
use std::sync::Arc;
use winit::dpi::LogicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

/// Configuration for creating a hosted Astra window with shared platform polish.
#[derive(Debug, Clone)]
pub struct HostedWindowSpec {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub min_size: Option<(f64, f64)>,
    pub unified_titlebar: bool,
    pub vibrancy: bool,
    pub ime: bool,
    pub initially_hidden: bool,
}

impl HostedWindowSpec {
    /// Creates a standard desktop window spec with macOS unified titlebar, vibrancy, and IME.
    #[must_use]
    pub fn desktop(title: impl Into<String>, width: f64, height: f64) -> Self {
        Self {
            title: title.into(),
            width,
            height,
            min_size: None,
            unified_titlebar: true,
            vibrancy: true,
            ime: true,
            initially_hidden: false,
        }
    }

    #[must_use]
    pub const fn with_min_size(mut self, width: f64, height: f64) -> Self {
        self.min_size = Some((width, height));
        self
    }

    #[must_use]
    pub const fn with_unified_titlebar(mut self, enabled: bool) -> Self {
        self.unified_titlebar = enabled;
        self
    }

    #[must_use]
    pub const fn with_vibrancy(mut self, enabled: bool) -> Self {
        self.vibrancy = enabled;
        self
    }

    #[must_use]
    pub const fn with_initially_hidden(mut self, hidden: bool) -> Self {
        self.initially_hidden = hidden;
        self
    }
}

/// Creates a native `winit` window with unified chrome, macOS vibrancy, and IME configured.
pub fn create_hosted_window(
    event_loop: &ActiveEventLoop,
    spec: HostedWindowSpec,
) -> Result<Arc<Window>, String> {
    let mut attrs = Window::default_attributes()
        .with_title(spec.title)
        .with_inner_size(LogicalSize::new(spec.width, spec.height));
    if let Some((min_w, min_h)) = spec.min_size {
        attrs = attrs.with_min_inner_size(LogicalSize::new(min_w, min_h));
    }
    if spec.initially_hidden {
        attrs = attrs.with_visible(false);
    }
    if spec.vibrancy {
        attrs = attrs.with_transparent(true);
    }
    if spec.unified_titlebar {
        attrs = apply_unified_titlebar(attrs);
    }
    #[cfg(target_arch = "wasm32")]
    let attrs = {
        use winit::platform::web::WindowAttributesExtWebSys;
        attrs.with_append(true).with_focusable(true)
    };
    let window = Arc::new(
        event_loop
            .create_window(attrs)
            .map_err(|e| format!("create window: {e}"))?,
    );
    if spec.vibrancy {
        install_macos_vibrancy(&window);
    }
    if spec.ime {
        window.set_ime_allowed(true);
    }
    Ok(window)
}

/// Registers OS appearance (light/dark) and fullscreen transition observers.
/// No-ops on platforms without native notifications.
pub fn install_window_observers(
    on_theme_change: impl Fn() + Send + Sync + 'static,
    on_fullscreen_finish: impl Fn() + Send + Sync + 'static,
) {
    install_system_theme_observer(on_theme_change);
    install_fullscreen_transition_observer(on_fullscreen_finish);
}
