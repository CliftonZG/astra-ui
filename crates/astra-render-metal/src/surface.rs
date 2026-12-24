//! Native `CAMetalLayer` drawable presenter for `astra-render-metal`.
//!
//! Creates and manages a `metal::MetalLayer` directly with zero `wgpu` surface abstraction.

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use core_graphics_types::geometry::CGSize;
    use metal::{
        CommandQueue, Device, MTLClearColor, MTLLoadAction, MTLPixelFormat, MTLStoreAction,
        MetalLayer, RenderPassDescriptor,
    };

    /// Direct `CAMetalLayer` wrapper ready to attach to an `NSView` or `UIView`.
    pub struct MetalSurface {
        layer: MetalLayer,
        pixel_format: MTLPixelFormat,
        drawable_size: (u32, u32),
    }

    impl MetalSurface {
        /// Creates a new `CAMetalLayer` bound to `device` with the given physical dimensions.
        #[must_use]
        pub fn new(
            device: &Device,
            width: u32,
            height: u32,
            pixel_format: MTLPixelFormat,
        ) -> Self {
            let layer = MetalLayer::new();
            layer.set_device(device);
            layer.set_pixel_format(pixel_format);
            layer.set_presents_with_transaction(false);
            let w = width.max(1);
            let h = height.max(1);
            layer.set_drawable_size(CGSize::new(f64::from(w), f64::from(h)));
            Self {
                layer,
                pixel_format,
                drawable_size: (w, h),
            }
        }

        /// Updates the layer's physical drawable dimensions.
        pub fn resize(&mut self, width: u32, height: u32) {
            let w = width.max(1);
            let h = height.max(1);
            self.drawable_size = (w, h);
            self.layer
                .set_drawable_size(CGSize::new(f64::from(w), f64::from(h)));
        }

        /// Returns the current physical `(width, height)` drawable size.
        #[must_use]
        pub fn drawable_size(&self) -> (u32, u32) {
            self.drawable_size
        }

        /// Returns the configured pixel format.
        #[must_use]
        pub fn pixel_format(&self) -> MTLPixelFormat {
            self.pixel_format
        }

        /// Borrows the underlying `metal::MetalLayer` for attaching to an `NSView` / `UIView`.
        #[must_use]
        pub fn layer(&self) -> &MetalLayer {
            &self.layer
        }

        /// Acquires the next drawable, encodes a clear pass, presents it, and commits.
        ///
        /// Runs inside an Objective-C `autoreleasepool` so Metal drawables, encoders, and
        /// command buffers are released promptly instead of accumulating inside `winit`.
        ///
        /// Returns `false` if no drawable is currently available.
        pub fn present_clear(
            &self,
            queue: &CommandQueue,
            clear: MTLClearColor,
            draw: impl FnOnce(&metal::RenderCommandEncoderRef),
        ) -> bool {
            objc::rc::autoreleasepool(|| {
                let Some(drawable) = self.layer.next_drawable() else {
                    return false;
                };
                let pass = RenderPassDescriptor::new();
                let attachment = pass.color_attachments().object_at(0).expect("attachment 0");
                attachment.set_texture(Some(drawable.texture()));
                attachment.set_load_action(MTLLoadAction::Clear);
                attachment.set_store_action(MTLStoreAction::Store);
                attachment.set_clear_color(clear);

                let cmd = queue.new_command_buffer();
                let encoder = cmd.new_render_command_encoder(pass);
                draw(encoder);
                encoder.end_encoding();
                cmd.present_drawable(drawable);
                cmd.commit();
                true
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn metal_surface_initializes_and_resizes_drawable() {
            let device = Device::system_default().expect("Metal device");
            let mut surface = MetalSurface::new(&device, 640, 480, MTLPixelFormat::BGRA8Unorm_sRGB);
            assert_eq!(surface.drawable_size(), (640, 480));
            assert_eq!(surface.pixel_format(), MTLPixelFormat::BGRA8Unorm_sRGB);

            surface.resize(1240, 840);
            assert_eq!(surface.drawable_size(), (1240, 840));
            surface.resize(0, 0);
            assert_eq!(surface.drawable_size(), (1, 1));
        }
    }
}
