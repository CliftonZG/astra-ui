//! Shared lifecycle for one or many native windows and a browser canvas.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod automation_bridge;
mod events;
pub mod multi_window;
mod render;
#[cfg(test)]
mod runner_tests;

use crate::{wake, AppConfig, FrameContext, ManagedApp, PluginRegistry, WgpuRendererFactory};
#[cfg(any(test, target_arch = "wasm32"))]
use crate::AppRenderer;
use astra::events::{KeyMods, UiEvent};
use astra::AstraApp;
#[cfg(test)]
use astra_render::EffectQuality;
use astra_style_layout::{StyleSheet, ThemeTokens};
use astra_widgets::View;
use winit::application::ApplicationHandler;
use winit::event_loop::EventLoop;

#[cfg(target_arch = "wasm32")]
pub(crate) type PendingRenderer =
    std::rc::Rc<std::cell::RefCell<Option<Result<Box<dyn AppRenderer>, String>>>>;

pub(crate) fn event_loop(_config: &AppConfig) -> EventLoop<()> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "android")]
    {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        let app = _config.android_app.clone().expect(
            "Android requires the activity from android_main; pass it to AppConfig::android_app before run_app",
        );
        builder.with_android_app(app);
    }
    let event_loop = builder
        .build()
        .expect("create the window event loop once on the UI thread");
    wake::install(event_loop.create_proxy());
    event_loop
}

pub(crate) fn launch(event_loop: EventLoop<()>, app: impl ApplicationHandler + 'static) {
    #[cfg(target_arch = "wasm32")]
    {
        use winit::platform::web::EventLoopExtWebSys;
        event_loop.spawn_app(app);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = app;
        event_loop
            .run_app(&mut app)
            .expect("the window event loop could not continue");
    }
}

impl<V: View, B: FnMut() -> V> ManagedApp<B> {
    pub(crate) fn new(mut config: AppConfig, build: B) -> Self {
        let theme = config.theme.clone().unwrap_or_else(|| {
            if config.dark_mode {
                ThemeTokens::dark()
            } else {
                ThemeTokens::light()
            }
        });
        let mut astra = AstraApp::new(theme, StyleSheet::default());
        for (style, bytes, weight) in std::mem::take(&mut config.fonts) {
            if !astra.text_engine.register_font(style, bytes, weight) {
                eprintln!("Astra: could not load {style:?}; provide a valid font file via AppConfig::font");
            }
        }
        #[cfg(target_os = "macos")]
        astra.set_scroll_physics(astra_widgets::ScrollPhysics::Bouncing);
        Self {
            size: (config.width, config.height),
            config,
            build,
            astra,
            modifiers: Default::default(),
            window: None,
            renderer_factory: Box::new(WgpuRendererFactory),
            backend: None,
            scale_factor: 1.,
            cursor: (0., 0.),
            last_cursor_icon: Default::default(),
            occluded: false,
            plugins: PluginRegistry::new(),
            started: web_time::Instant::now(),
            last_frame_ms: 0.,
            initialized: false,
            rebuild_requested: false,
            animating: false,
            last_ime_rect: None,
            #[cfg(not(target_arch = "wasm32"))]
            automation: Default::default(),
            #[cfg(all(feature = "accesskit", not(target_arch = "wasm32")))]
            a11y: None,
            #[cfg(target_arch = "wasm32")]
            pending_renderer: Default::default(),
        }
    }
}
