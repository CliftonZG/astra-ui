//! Shared `wgpu` instance, adapter, device, and queue context for multi-window rendering.

use std::sync::Arc;

/// Reference-counted `wgpu` GPU context shared across one or more [`crate::WgpuBackend`] windows.
pub struct GpuContext {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
}

impl GpuContext {
    /// Requests a compatible adapter and logical device/queue for `surface` and wraps them in `Arc`.
    pub fn new_for_surface(
        instance: wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> Result<Arc<Self>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (instance, surface);
            Err(
                "WebGPU initialization is asynchronous; await GpuContext::request_for_surface"
                    .into(),
            )
        }
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(Self::request_for_surface(instance, surface))
    }

    /// Request a device without blocking a browser's main thread.
    pub async fn request_for_surface(
        instance: wgpu::Instance,
        surface: &wgpu::Surface<'_>,
    ) -> Result<Arc<Self>, String> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| "No compatible GPU adapter found".to_string())?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("astra-wgpu-device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;

        Ok(Arc::new(Self {
            instance,
            adapter,
            device,
            queue,
        }))
    }

    /// Returns a reference to the underlying [`wgpu::Device`].
    #[must_use]
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Returns a reference to the underlying [`wgpu::Queue`].
    #[must_use]
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Returns a reference to the underlying [`wgpu::Instance`].
    #[must_use]
    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    /// Returns a reference to the underlying [`wgpu::Adapter`].
    #[must_use]
    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    /// Selects an sRGB-preferred surface format and configures `surface` for `width x height`.
    pub(crate) fn configure_surface(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
    ) -> wgpu::SurfaceConfiguration {
        let caps = surface.get_capabilities(&self.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(caps.formats[0]);
        let alpha_mode = caps
            .alpha_modes
            .iter()
            .copied()
            .find(|m| matches!(m, wgpu::CompositeAlphaMode::PostMultiplied))
            .or_else(|| {
                caps.alpha_modes
                    .iter()
                    .copied()
                    .find(|m| matches!(m, wgpu::CompositeAlphaMode::PreMultiplied))
            })
            .unwrap_or(caps.alpha_modes[0]);
        // Browser canvases expose linear UNORM storage. Render through a compatible
        // sRGB view so the same linear shader colors are valid on every backend.
        let srgb = format.add_srgb_suffix();
        let use_srgb_view = cfg!(target_arch = "wasm32") && srgb != format;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | (caps.usages & wgpu::TextureUsages::COPY_SRC),
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: if use_srgb_view {
                vec![srgb]
            } else {
                Vec::new()
            },
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&self.device, &config);
        config
    }
}
