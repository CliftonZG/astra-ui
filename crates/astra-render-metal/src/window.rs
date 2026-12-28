//! High-level windowed Metal renderer ready to attach to an AppKit `NSView` / UIKit `UIView`
//! or plug into `astra_app::AppRenderer` with unified painter-order encoding and GPU ring sync.

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use crate::encoders::draw::native::MetalBufferRing;
    use crate::encoders::frame::native::{
        encode_display_list_unified_ring, UnifiedFrameParams, UnifiedPipelines,
    };
    use crate::encoders::frame::UnifiedFrameConfig;
    use crate::encoders::text::native::upload_atlas_r8;
    use crate::pipelines::gradient::native::GradientPipeline;
    use crate::pipelines::image::native::ImagePipeline;
    use crate::pipelines::quad::native::QuadPipeline;
    use crate::pipelines::ripple::native::RipplePipeline;
    use crate::pipelines::text::native::TextPipeline;
    use crate::surface::native::MetalSurface;
    use crate::video::native::{MetalVideoPipeline, MetalVideoTexturePool};
    use crate::MetalBackend;
    use astra_render::{DisplayList, EffectQuality};
    use astra_text::{FontStyle, TextEngine};
    use metal::{
        MTLClearColor, MTLOrigin, MTLPixelFormat, MTLRegion, MTLSize, MTLTextureUsage, Texture,
        TextureDescriptor,
    };
    use std::collections::HashMap;

    /// Complete native Metal windowed renderer with unified painter-order encoding,
    /// GPU-synchronized triple-buffered vertex ring, glyph atlas management, and image cache.
    pub struct MetalWindowRenderer {
        backend: MetalBackend,
        surface: MetalSurface,
        quads: QuadPipeline,
        gradients: GradientPipeline,
        images: ImagePipeline,
        text_pipe: TextPipeline,
        ripples: RipplePipeline,
        video_pipe: MetalVideoPipeline,
        video_pool: MetalVideoTexturePool,
        vertex_ring: MetalBufferRing,
        atlas_tex: Option<Texture>,
        atlas_size: (u64, u64),
        textures: HashMap<u64, Texture>,
        clear_srgb: (f64, f64, f64, f64),
        effect_quality: EffectQuality,
    }

    impl MetalWindowRenderer {
        /// Initializes all native Metal pipelines and a `CAMetalLayer` sized to `(width, height)`.
        pub fn new(width: u32, height: u32) -> Result<Self, String> {
            let backend = MetalBackend::new_headless().map_err(|e| e.to_string())?;
            let fmt = MTLPixelFormat::BGRA8Unorm;
            let surface = MetalSurface::new(backend.device(), width, height, fmt);
            let quads = QuadPipeline::new(backend.device(), fmt)?;
            let gradients = GradientPipeline::new(backend.device(), fmt)?;
            let images = ImagePipeline::new(backend.device(), fmt)?;
            let text_pipe = TextPipeline::new(backend.device(), fmt)?;
            let ripples = RipplePipeline::new(backend.device(), fmt)?;
            let video_pipe = MetalVideoPipeline::new(backend.device(), fmt)?;
            Ok(Self {
                backend,
                surface,
                quads,
                gradients,
                images,
                text_pipe,
                ripples,
                video_pipe,
                video_pool: MetalVideoTexturePool::new(),
                vertex_ring: MetalBufferRing::new(),
                atlas_tex: None,
                atlas_size: (0, 0),
                textures: HashMap::new(),
                clear_srgb: (0.067, 0.075, 0.094, 1.0),
                effect_quality: EffectQuality::Ultra,
            })
        }

        /// Attaches the underlying `CAMetalLayer` to an AppKit `NSView` pointer.
        ///
        /// # Safety
        /// `ns_view` must be a valid non-null `NSView` pointer on the main thread.
        #[cfg(target_os = "macos")]
        pub unsafe fn attach_to_ns_view(&self, ns_view: *mut std::ffi::c_void) {
            self.surface.attach_to_ns_view(ns_view);
        }

        /// Borrows the underlying [`MetalSurface`].
        #[must_use]
        pub fn surface(&self) -> &MetalSurface {
            &self.surface
        }

        /// Returns the active GPU device name.
        #[must_use]
        pub fn device_name(&self) -> String {
            self.backend.device_name()
        }

        /// Sets the sRGB clear color (`0.0..=1.0`).
        pub fn set_clear_color(&mut self, r: f64, g: f64, b: f64, a: f64) {
            self.clear_srgb = (r, g, b, a);
        }

        /// Sets the visual effect tier used when resolving [`astra_render::DrawCommand::BackdropSurface`].
        pub fn set_effect_quality(&mut self, quality: EffectQuality) {
            self.effect_quality = quality;
        }

        /// Resizes the `CAMetalLayer` physical drawable.
        pub fn resize(&mut self, width: u32, height: u32) {
            self.surface.resize(width, height);
        }

        /// Uploads any dynamic RGBA8 images queued via `astra_render::submit_rgba_image`.
        pub fn drain_pending_images(&mut self) -> usize {
            let pending = astra_render::take_pending_rgba_images();
            let count = pending.len();
            for img in pending {
                self.upload_image_rgba8(img.id, img.width, img.height, &img.rgba);
            }
            count
        }

        /// Uploads or replaces an RGBA8 image texture referenced by `ImageBlit`/`RoundedImage`.
        pub fn upload_image_rgba8(&mut self, texture_id: u64, width: u32, height: u32, rgba: &[u8]) {
            let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
            if width == 0 || height == 0 || rgba.len() < expected {
                return;
            }
            let desc = TextureDescriptor::new();
            desc.set_pixel_format(MTLPixelFormat::RGBA8Unorm_sRGB);
            desc.set_width(u64::from(width));
            desc.set_height(u64::from(height));
            desc.set_usage(MTLTextureUsage::ShaderRead);
            let tex = self.backend.device().new_texture(&desc);
            let region = MTLRegion {
                origin: MTLOrigin { x: 0, y: 0, z: 0 },
                size: MTLSize {
                    width: u64::from(width),
                    height: u64::from(height),
                    depth: 1,
                },
            };
            tex.replace_region(region, 0, rgba.as_ptr().cast(), u64::from(width) * 4);
            self.textures.insert(texture_id, tex);
        }

        /// Releases a previously uploaded image texture.
        pub fn remove_image(&mut self, texture_id: u64) {
            self.textures.remove(&texture_id);
        }

        /// Drains pending video frames from [`astra_render::take_pending_video_frames`]
        /// into the Metal video texture pool.
        pub fn drain_pending_video_frames(&mut self) -> usize {
            self.video_pool.drain_pending_frames(self.backend.device())
        }

        /// Mutably borrows the Metal video texture pool (e.g. for zero-copy `IOSurface` binding).
        pub fn video_pool_mut(&mut self) -> &mut MetalVideoTexturePool {
            &mut self.video_pool
        }

        /// Renders `list` in strict painter order and presents the drawable.
        ///
        /// Returns `false` if no drawable was available for this frame.
        pub fn render_display_list(
            &mut self,
            list: &DisplayList,
            text_engine: &mut TextEngine,
            viewport: (f32, f32),
            scale_factor: f32,
            default_style: FontStyle,
        ) -> bool {
            let _ = self.drain_pending_video_frames();
            let aw = u64::from(text_engine.atlas().width());
            let ah = u64::from(text_engine.atlas().height());
            if self.atlas_tex.is_none() || self.atlas_size != (aw, ah) {
                let tex = TextPipeline::create_atlas_texture(self.backend.device(), aw, ah);
                upload_atlas_r8(&tex, aw, ah, text_engine.atlas().pixels());
                self.atlas_tex = Some(tex);
                self.atlas_size = (aw, ah);
            }
            let atlas_tex = self.atlas_tex.as_ref().expect("atlas texture");

            let a = self.clear_srgb.3.clamp(0.0, 1.0);
            let clear = MTLClearColor::new(
                self.clear_srgb.0.clamp(0.0, 1.0) * a,
                self.clear_srgb.1.clamp(0.0, 1.0) * a,
                self.clear_srgb.2.clamp(0.0, 1.0) * a,
                a,
            );
            let drawable = self.surface.drawable_size();
            let cfg = UnifiedFrameConfig {
                viewport,
                scale_factor,
                drawable_size: (u64::from(drawable.0), u64::from(drawable.1)),
                default_style,
                effect_quality: self.effect_quality,
            };

            self.vertex_ring.begin_frame();
            let pipelines = UnifiedPipelines {
                quad: &self.quads,
                gradient: &self.gradients,
                image: &self.images,
                text: &self.text_pipe,
                ripple: &self.ripples,
                video: Some((&self.video_pipe, &self.video_pool)),
            };
            let device = self.backend.device();
            let textures = &self.textures;
            let ring = &mut self.vertex_ring;

            let committed =
                self.surface
                    .present_clear_tracked(self.backend.command_queue(), clear, |encoder| {
                        let _ = encode_display_list_unified_ring(
                            device,
                            encoder,
                            &pipelines,
                            atlas_tex,
                            textures,
                            ring,
                            UnifiedFrameParams {
                                list,
                                text_engine,
                                config: &cfg,
                            },
                        );
                    });
            if let Some(cmd) = committed {
                self.vertex_ring.track_command_buffer(&cmd);
                true
            } else {
                false
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn metal_window_renderer_initializes_all_pipelines_and_uploads_image() {
            let mut renderer = MetalWindowRenderer::new(800, 600).expect("init MetalWindowRenderer");
            assert!(!renderer.device_name().is_empty());
            renderer.set_clear_color(0.1, 0.1, 0.12, 1.0);
            renderer.set_effect_quality(EffectQuality::Balanced);
            renderer.resize(1280, 720);
            assert_eq!(renderer.surface().drawable_size(), (1280, 720));
            renderer.upload_image_rgba8(1, 2, 2, &[255u8; 16]);
            renderer.remove_image(1);
        }
    }
}
