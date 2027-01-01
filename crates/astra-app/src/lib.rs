//! Window runner for [`astra::AstraApp`]. Use [`run_app`] to build a view, handle
//! input and present retained frames with `wgpu`. [`MultiWindowApp`] shares the
//! same input and rendering code across named windows.

mod platform;
mod runner;
mod shell;
pub use platform::{haptics, input};
#[cfg(target_os = "macos")]
pub use platform::macos_menu;
pub use runner::multi_window;
pub use shell::{capabilities, menu, overlay, plugin, protocol, windows};
pub mod security;
pub use capabilities::{CapabilityPolicy, CapabilitySet, Permission};
pub use haptics::{trigger_haptic, HapticPattern};
#[cfg(target_os = "macos")]
pub use macos_menu::{
    build_ns_menu, clear_menu_action_handler, install_macos_menu_bar, set_menu_action_handler,
    MacOsTray,
};
pub use menu::{MenuItem, TrayConfig};
pub use multi_window::MultiWindowApp;
pub use overlay::OverlayWindowConfig;
pub use plugin::{AstraPlugin, PluginRegistry};
pub use protocol::ProtocolRegistry;
pub use windows::{WindowEntry, WindowManager};

#[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
pub use platform::a11y;
pub mod host;
mod wake;
pub use wake::{
    cursor_pos, frame_time, request_animation_frame, set_app_theme, set_frame_time_for_test, wake,
    window_size,
};
/// Font slots for [`AppConfig::font`].
pub use astra_text::FontStyle;

use astra::AstraApp;
use astra_render::{DisplayList, EffectQuality, Rect, RenderBackend};
use astra_render_wgpu::WgpuBackend;
use astra_style_layout::ThemeTokens;
use astra_text::TextEngine;
use astra_widgets::View;
use std::sync::Arc;
use winit::keyboard::ModifiersState;
use winit::window::Window;

/// Per-frame render payload passed to any [`AppRenderer`] strategy.
pub struct FrameContext<'a> {
    pub display_list: &'a DisplayList,
    pub width: f32,
    pub height: f32,
    pub scale_factor: f32,
    pub default_style: FontStyle,
    pub text_engine: &'a mut TextEngine,
    /// Changed logical bounds, or `None` for a full presentation (resize, expose or first draw).
    pub damage: Option<Rect>,
}

/// Strategy trait decoupling the internal managed app from any concrete GPU backend (OCP).
///
/// New backends (Metal, Vulkan, DX12, software) implement this trait in their own crate
/// and plug into [`run_app_with_renderer`] without modifying `astra-app`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` must implement AppRenderer to draw Astra frames"
)]
pub trait AppRenderer {
    fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64);
    fn set_effect_quality(&mut self, quality: EffectQuality);
    fn on_resize(&mut self, width: u32, height: u32);
    fn render_frame(&mut self, frame: FrameContext<'_>);
    /// Read back actual rendered pixels on explicit devtools requests.
    fn capture_frame(
        &mut self,
        _engine: &mut TextEngine,
    ) -> Result<astra_render_software::RgbaCanvas, String> {
        Err("the active renderer does not support pixel readback".into())
    }
}

/// Factory strategy creating an [`AppRenderer`] once a native [`Window`] is ready.
#[diagnostic::on_unimplemented(
    message = "implement RendererFactory::create to initialize the renderer for a window"
)]
pub trait RendererFactory {
    fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String>;

    #[cfg(target_arch = "wasm32")]
    fn create_async(&mut self, window: Arc<Window>) -> RendererFuture {
        let result = self.create(window);
        Box::pin(async { result })
    }
}

#[cfg(target_arch = "wasm32")]
pub type RendererFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Box<dyn AppRenderer>, String>>>>;

impl AppRenderer for WgpuBackend {
    fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        WgpuBackend::set_clear_color(self, r, g, b, a);
    }

    fn set_effect_quality(&mut self, quality: EffectQuality) {
        WgpuBackend::set_effect_quality(self, quality);
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        RenderBackend::on_resize(self, width, height);
    }

    fn render_frame(&mut self, frame: FrameContext<'_>) {
        self.set_scale_factor(f64::from(frame.scale_factor));
        for img in astra_render::take_pending_rgba_images() {
            self.upload_image(img.id, img.width, img.height, &img.rgba);
        }
        self.begin_backdrop();
        self.begin_overlay();
        self.swap_text_engine(frame.text_engine);
        self.submit_overlay_styled(
            frame.display_list,
            frame.width,
            frame.height,
            frame.default_style,
        );
        self.present_ui(frame.damage);
        self.swap_text_engine(frame.text_engine);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn capture_frame(
        &mut self,
        engine: &mut TextEngine,
    ) -> Result<astra_render_software::RgbaCanvas, String> {
        self.swap_text_engine(engine);
        let image = self.capture_framebuffer();
        self.swap_text_engine(engine);
        image
    }
}

/// Default [`RendererFactory`] producing the cross-platform [`WgpuBackend`].
pub struct WgpuRendererFactory;

impl RendererFactory for WgpuRendererFactory {
    fn create(&mut self, window: Arc<Window>) -> Result<Box<dyn AppRenderer>, String> {
        WgpuBackend::new(window)
            .map(|b| Box::new(b) as Box<dyn AppRenderer>)
            .map_err(|e| e.to_string())
    }

    #[cfg(target_arch = "wasm32")]
    fn create_async(&mut self, window: Arc<Window>) -> RendererFuture {
        Box::pin(async move {
            let renderer = WgpuBackend::new_async(window).await?;
            Ok(Box::new(renderer) as Box<dyn AppRenderer>)
        })
    }
}

/// Window and theme configuration for [`run_app`].
#[derive(Debug, Clone)]
pub struct AppConfig {
    #[cfg(target_os = "android")]
    pub android_app: Option<winit::platform::android::activity::AndroidApp>,
    pub title: String,
    pub width: f32,
    pub height: f32,
    pub min_size: Option<(f32, f32)>,
    pub dark_mode: bool,
    /// Explicit startup theme. When `None`, `dark_mode` selects the stock dark/light tokens; when
    /// `Some`, these tokens are used verbatim (e.g. an app's own palette). Runtime changes go
    /// through [`set_app_theme`].
    pub theme: Option<ThemeTokens>,
    pub effect_quality: EffectQuality,
    /// Enable native macOS vibrancy / transparent Metal alpha compositing behind translucent UI.
    pub vibrancy: bool,
    /// Fonts to bind before the first frame: `(slot, file bytes, wght)`. See [`AppConfig::font`].
    pub fonts: Vec<(FontStyle, Vec<u8>, Option<f32>)>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            #[cfg(target_os = "android")]
            android_app: None,
            title: "Astra App".into(),
            width: 720.0,
            height: 480.0,
            min_size: None,
            dark_mode: true,
            theme: None,
            effect_quality: EffectQuality::Ultra,
            vibrancy: false,
            fonts: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Supply the activity passed to `android_main` before calling `run_app` on Android.
    #[cfg(target_os = "android")]
    #[must_use]
    pub fn android_app(mut self, app: winit::platform::android::activity::AndroidApp) -> Self {
        self.android_app = Some(app);
        self
    }

    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = width.max(240.0);
        self.height = height.max(160.0);
        self
    }

    #[must_use]
    pub fn min_size(mut self, width: f32, height: f32) -> Self {
        self.min_size = Some((width.max(1.0), height.max(1.0)));
        self
    }

    #[must_use]
    pub fn dark_mode(mut self, dark: bool) -> Self {
        self.dark_mode = dark;
        self
    }

    /// Start with an explicit theme (an app's own palette) instead of the stock dark/light tokens.
    #[must_use]
    pub fn theme(mut self, theme: ThemeTokens) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Enable native macOS vibrancy / transparent Metal compositing behind translucent UI.
    #[must_use]
    pub fn vibrancy(mut self, enabled: bool) -> Self {
        self.vibrancy = enabled;
        self
    }

    /// Bind a font file to a slot (`Sans`, `SansMedium`, `SansBold`, `Display`, …) instead of the
    /// system face; a variable font renders at `weight` on its `wght` axis. Invalid bytes are
    /// ignored, keeping the system face.
    #[must_use]
    pub fn font(mut self, style: FontStyle, bytes: Vec<u8>, weight: Option<f32>) -> Self {
        self.fonts.push((style, bytes, weight));
        self
    }
}

struct ManagedApp<B> {
    modifiers: ModifiersState,
    config: AppConfig,
    build: B,
    astra: AstraApp,
    window: Option<Arc<Window>>,
    renderer_factory: Box<dyn RendererFactory>,
    #[cfg(target_arch = "wasm32")]
    pending_renderer: runner::PendingRenderer,
    backend: Option<Box<dyn AppRenderer>>,
    size: (f32, f32),
    scale_factor: f64,
    cursor: (f32, f32),
    last_cursor_icon: winit::window::CursorIcon,
    occluded: bool,
    plugins: PluginRegistry,
    /// When the app started, for the per-frame animation clock (`frame_time`).
    started: web_time::Instant,
    last_frame_ms: f64,
    initialized: bool,
    rebuild_requested: bool,
    /// The last build asked for another animation frame; the loop keeps drawing while true.
    animating: bool,
    /// Cached IME cursor rect last pushed to the OS window (avoids redundant platform calls).
    last_ime_rect: Option<Rect>,
    /// Opt-in loopback automation bridge enabled when `ASTRA_DEVTOOLS_PORT` is set.
    #[cfg(not(target_arch = "wasm32"))]
    automation: runner::automation_bridge::AutomationState,
    /// Native OS screen-reader adapter (VoiceOver / Narrator / Orca) when built with `accesskit`.
    #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
    a11y: Option<a11y::A11yBridge>,
}

/// Launches a native GPU window with default [`AppConfig`] settings and the given title.
///
/// Use [`run_app`] directly when customizing size, theme, fonts, or effect quality.
pub fn run<V: View>(title: impl Into<String>, build: impl FnMut() -> V + 'static) {
    run_app(AppConfig::default().title(title), build);
}

/// Launches a native GPU window running the real [`AstraApp`] pipeline using the default `wgpu` backend.
pub fn run_app<V: View>(config: AppConfig, build: impl FnMut() -> V + 'static) {
    run_app_with_renderer(
        config,
        PluginRegistry::new(),
        Box::new(WgpuRendererFactory),
        build,
    );
}

/// Launches a native GPU window with registered [`AstraPlugin`] lifecycle hooks using the default `wgpu` backend.
pub fn run_app_with_plugins<V: View>(
    config: AppConfig,
    plugins: PluginRegistry,
    build: impl FnMut() -> V + 'static,
) {
    run_app_with_renderer(config, plugins, Box::new(WgpuRendererFactory), build);
}

/// Launches a native GPU window with a caller-supplied [`RendererFactory`] strategy (OCP).
pub fn run_app_with_renderer<V: View>(
    config: AppConfig,
    plugins: PluginRegistry,
    renderer_factory: Box<dyn RendererFactory>,
    build: impl FnMut() -> V + 'static,
) {
    let event_loop = runner::event_loop(&config);
    let mut app = ManagedApp::new(config, build);
    app.plugins = plugins;
    app.renderer_factory = renderer_factory;
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.automation = runner::automation_bridge::AutomationState::from_env();
    }
    runner::launch(event_loop, app);
}

/// Compiles the workspace guides as doctests so their code blocks cannot rot.
///
/// `astra-app` is the only crate that can see the whole public surface the guides
/// use (`astra::prelude::*` plus `run_app`), so the guides are attached here.
/// `cargo test --doc -p astra-app` fails if any guide example stops compiling.
#[doc = include_str!("../../../README.md")]
#[doc = include_str!("../../../docs/GETTING_STARTED.md")]
#[doc = include_str!("../../../docs/COOKBOOK.md")]
#[doc = include_str!("../../../docs/FRAMEWORK_LESSONS.md")]
#[cfg(doc)]
mod _guide_doctests {}
