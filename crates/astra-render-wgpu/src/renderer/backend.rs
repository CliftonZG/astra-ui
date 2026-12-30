//! Retained multi-layer `wgpu` backend with offscreen backdrop caching, partial-damage
//! scissor passes, grow-only GPU vertex buffers, Swash R8 glyph atlas, and SDF shapes.

mod batches;
mod init;
mod layers_pass;
#[cfg(not(target_arch = "wasm32"))]
mod mailbox;
mod present;
#[cfg(not(target_arch = "wasm32"))]
pub mod threaded;
pub(crate) mod video_pass;

#[cfg(not(target_arch = "wasm32"))]
pub use threaded::ThreadedWgpuRenderer;

use astra_render::{DisplayList, EffectQuality, RenderBackend};
use astra_text::{FontStyle, TextEngine};
use std::sync::Arc;
use winit::window::Window;

use crate::glass::{GlassBatch, GlassPipeline};
use crate::gpu_cache::{GpuFrameStats, LayerSurfaceCache, ReusableVertexBuffer};
use crate::gpu_context::GpuContext;
use crate::image_pipeline::{ImageDrawBatch, ImagePipeline};
use crate::node_cache::{tessellate_epoch_safe, BackdropNodeCache, NodeUpdateCtx};
use crate::tessellator::{srgb_to_linear, tessellate_display_list_with_effects, BatchOp, DrawBatch};
use crate::video::{VideoPipeline, VideoTexturePool};
use video_pass::VideoDrawCmd;

/// Live GPU renderer targeting Metal (macOS), Vulkan (Linux/Android), DX12 (Windows), or WebGPU.
pub struct WgpuBackend {
    surface: wgpu::Surface<'static>,
    target_format: wgpu::TextureFormat,
    gpu: Arc<GpuContext>,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    blit_pipeline: Option<wgpu::RenderPipeline>,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    layer_bgl: wgpu::BindGroupLayout,
    layer_sampler: wgpu::Sampler,
    /// Offscreen backdrop + composed textures, lazily allocated only when Liquid Glass
    /// overlays are active and reclaimed after going idle.
    layers: Option<LayerSurfaceCache>,
    layers_backdrop_valid: bool,
    layers_uv_size: (u32, u32),
    last_glass_used_at: Option<web_time::Instant>,
    backdrop_vbuf_atlas_epoch: u64,
    glass: Option<GlassPipeline>,
    image_pipeline: Option<ImagePipeline>,
    video_pool: Option<VideoTexturePool>,
    video_pipeline: Option<VideoPipeline>,
    effect_quality: EffectQuality,
    backdrop_vbuf: ReusableVertexBuffer,
    overlay_pre_vbuf: ReusableVertexBuffer,
    overlay_vbuf: ReusableVertexBuffer,
    blit_vbuf: wgpu::Buffer,
    text_engine: TextEngine,
    scale_factor: f32,
    surface_dirty: bool,
    last_resize_at: web_time::Instant,
    clear_color: wgpu::Color,
    backdrop_batches: Vec<DrawBatch>,
    backdrop_cache: BackdropNodeCache,
    overlay_pre_batches: Vec<DrawBatch>,
    overlay_batches: Vec<DrawBatch>,
    overlay_glass_batches: Vec<GlassBatch>,
    backdrop_image_batches: Vec<ImageDrawBatch>,
    overlay_image_batches: Vec<ImageDrawBatch>,
    overlay_pre_order: Vec<BatchOp>,
    overlay_post_order: Vec<BatchOp>,
    overlay_video_cmds: Vec<VideoDrawCmd>,
    bd_scratch: batches::BatchScratch,
    ov_pre_scratch: batches::BatchScratch,
    ov_scratch: batches::BatchScratch,
    pub stats: GpuFrameStats,
    pub last_quad_count: usize,
    pub frames_presented: u64,
    #[cfg(not(target_arch = "wasm32"))]
    capture: Option<Result<astra_render_software::RgbaCanvas, String>>,
}

impl WgpuBackend {
    /// Initializes a `wgpu` surface, device, retained offscreen layers, and SDF pipeline.
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        Self::new_with_text_engine(window, TextEngine::new())
    }

    /// Create a renderer asynchronously, allowing the WebGPU adapter to resolve.
    pub async fn new_async(window: Arc<Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        let gpu = GpuContext::request_for_surface(instance, &surface).await?;
        Self::new_with_surface(window, surface, gpu, TextEngine::new())
    }

    /// Like [`Self::new`], supplying an explicit [`TextEngine`] (e.g. [`TextEngine::empty()`]
    /// pre-populated with app fonts to avoid eager system-wide font scanning).
    pub fn new_with_text_engine(
        window: Arc<Window>,
        text_engine: TextEngine,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        let gpu = GpuContext::new_for_surface(instance, &surface)?;
        Self::new_with_surface(window, surface, gpu, text_engine)
    }

    /// Initializes a `WgpuBackend` reusing an existing shared [`GpuContext`].
    pub fn new_with_context(window: Arc<Window>, gpu: Arc<GpuContext>) -> Result<Self, String> {
        let surface = gpu
            .instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        Self::new_with_surface(window, surface, gpu, TextEngine::new())
    }

    /// Returns a cloned handle to the shared [`GpuContext`].
    #[must_use]
    pub fn gpu_context(&self) -> Arc<GpuContext> {
        Arc::clone(&self.gpu)
    }

    /// Sets the clear color from sRGB `[0.0, 1.0]` components, converting RGB to linear
    /// so `*Srgb` swapchains match exact dark and light hex values without washout.
    pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
        self.clear_color = wgpu::Color {
            r: f64::from(srgb_to_linear(r as f32)),
            g: f64::from(srgb_to_linear(g as f32)),
            b: f64::from(srgb_to_linear(b as f32)),
            a,
        };
    }

    /// Uploads or replaces a cached RGBA8 sRGB image texture on the GPU.
    pub fn upload_image(&mut self, id: u64, width: u32, height: u32, rgba: &[u8]) {
        let format = self.target_format;
        let gpu = &self.gpu;
        self.image_pipeline
            .get_or_insert_with(|| ImagePipeline::new(&gpu.device, format))
            .upload_rgba(&gpu.device, &gpu.queue, id, width, height, rgba);
    }

    /// Recycles `old_id`'s GPU texture/bind-group slot for `new_id` when dimensions match
    /// (zero allocation churn during LRU scrolling).
    pub fn recycle_image(
        &mut self,
        old_id: u64,
        new_id: u64,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let format = self.target_format;
        let gpu = &self.gpu;
        self.image_pipeline
            .get_or_insert_with(|| ImagePipeline::new(&gpu.device, format))
            .recycle_rgba(gpu, old_id, new_id, width, height, rgba);
    }

    /// Removes a cached GPU image texture by `id`.
    pub fn remove_image(&mut self, id: u64) -> bool {
        self.image_pipeline
            .as_mut()
            .is_some_and(|pipe| pipe.remove(id))
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = astra_render::PixelScale::new(scale_factor as f32, 1.).factor();
    }

    #[must_use]
    pub fn atlas_glyph_count(&self) -> usize {
        self.text_engine.atlas().glyph_count()
    }

    /// Swaps this backend's CPU [`TextEngine`] with `other` so hosts like `astra-app`
    /// can share a single glyph atlas, shape cache, and lazy fallback pool across
    /// layout (`AstraApp`) and GPU tessellation (`WgpuBackend`) with zero locking overhead.
    pub fn swap_text_engine(&mut self, other: &mut TextEngine) {
        std::mem::swap(&mut self.text_engine, other);
    }

    #[must_use]
    pub fn atlas_epoch(&self) -> u64 {
        self.text_engine.atlas_epoch()
    }

    /// Mutably borrows the internal [`TextEngine`] for shaped paragraph layout and measurements.
    pub fn text_engine_mut(&mut self) -> &mut TextEngine {
        &mut self.text_engine
    }

    /// Updates the global backdrop effect quality tier (Opaque / Lightweight / Balanced / Ultra).
    pub fn set_effect_quality(&mut self, quality: EffectQuality) {
        self.effect_quality = quality;
    }

    #[must_use]
    pub fn effect_quality(&self) -> EffectQuality {
        self.effect_quality
    }

    pub fn begin_backdrop(&mut self) {
        self.backdrop_batches.clear();
    }

    /// Re-tessellates and caches vertex batches for a single backdrop node ID.
    pub fn update_backdrop_node(
        &mut self,
        node_id: u64,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        self.backdrop_cache.update_node(
            node_id,
            list,
            NodeUpdateCtx {
                logical_w,
                logical_h,
                scale_factor: self.scale_factor,
                style,
                effect_quality: self.effect_quality,
            },
            &mut self.text_engine,
        );
    }

    /// Evicts a culled backdrop node from the cache so it stops drawing on subsequent frames.
    pub fn remove_backdrop_node(&mut self, node_id: u64) -> bool {
        self.backdrop_cache.remove_node(node_id)
    }

    /// Flattens all cached per-node backdrop batches into the next frame, automatically
    /// re-tessellating any clean nodes whose glyph UVs were invalidated by an atlas recycle.
    pub fn submit_cached_backdrop(&mut self) {
        self.backdrop_batches = self.backdrop_cache.collect_fresh_batches(
            self.scale_factor,
            &mut self.text_engine,
            self.effect_quality,
        );
    }

    pub fn begin_overlay(&mut self) {
        self.overlay_pre_batches.clear();
        self.overlay_batches.clear();
        self.overlay_glass_batches.clear();
        self.backdrop_image_batches.clear();
        self.overlay_image_batches.clear();
        self.overlay_pre_order.clear();
        self.overlay_post_order.clear();
        self.overlay_video_cmds.clear();
    }

    pub fn submit_backdrop_styled(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        let (batches, _) = tessellate_epoch_safe(
            list,
            logical_w,
            logical_h,
            self.scale_factor,
            &mut self.text_engine,
            style,
            self.effect_quality,
        );
        self.backdrop_batches.extend(batches);
    }

    pub fn submit_overlay_styled(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
        style: FontStyle,
    ) {
        let before = self.text_engine.atlas_epoch();
        let mut layer = tessellate_display_list_with_effects(
            list,
            logical_w,
            logical_h,
            self.scale_factor,
            &mut self.text_engine,
            style,
            self.effect_quality,
        );
        if self.text_engine.atlas_epoch() != before {
            layer = tessellate_display_list_with_effects(
                list,
                logical_w,
                logical_h,
                self.scale_factor,
                &mut self.text_engine,
                style,
                self.effect_quality,
            );
        }
        let pre_g_off = self.overlay_pre_batches.len();
        let pre_i_off = self.backdrop_image_batches.len();
        let post_g_off = self.overlay_batches.len();
        let post_i_off = self.overlay_image_batches.len();
        self.overlay_pre_batches.extend(layer.pre_glass);
        self.overlay_glass_batches.extend(layer.glass);
        self.backdrop_image_batches.extend(layer.pre_glass_images);
        self.overlay_image_batches.extend(layer.images);
        self.overlay_pre_order.extend(layer.pre_order.into_iter().map(|op| match op {
            BatchOp::Geometry(i) => BatchOp::Geometry(i + pre_g_off),
            BatchOp::Image(i) => BatchOp::Image(i + pre_i_off),
        }));
        self.overlay_post_order.extend(layer.post_order.into_iter().map(|op| match op {
            BatchOp::Geometry(i) => BatchOp::Geometry(i + post_g_off),
            BatchOp::Image(i) => BatchOp::Image(i + post_i_off),
        }));
        self.overlay_video_cmds.extend(layer.videos);
        self.overlay_batches.extend(layer.post_glass);
    }

    /// Backwards-compatible helper submitting directly into the backdrop layer.
    pub fn submit_display_list_logical(
        &mut self,
        list: &DisplayList,
        logical_w: f32,
        logical_h: f32,
    ) {
        self.submit_backdrop_styled(list, logical_w, logical_h, FontStyle::Sans);
    }
}

impl RenderBackend for WgpuBackend {
    fn begin_frame(&mut self) {
        self.begin_backdrop();
        self.begin_overlay();
    }

    fn submit_display_list(&mut self, list: &DisplayList) {
        let lw = self.config.width as f32 / self.scale_factor;
        let lh = self.config.height as f32 / self.scale_factor;
        self.submit_backdrop_styled(list, lw, lh, FontStyle::Sans);
    }

    fn present(&mut self) {
        self.present_full_backdrop();
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        if (width, height) == (self.config.width, self.config.height) {
            return;
        }
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.last_resize_at = web_time::Instant::now();
            // Defer swapchain + offscreen layer reallocation until the next frame presents
            // so rapid maximize/unmaximize resize bursts coalesce into a single GPU rebuild.
            self.surface_dirty = true;
        }
    }

    fn on_device_loss(&mut self) {
        self.surface.configure(&self.gpu.device, &self.config);
    }
}
