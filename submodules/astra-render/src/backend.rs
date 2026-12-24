//! Pluggable `RenderBackend` trait (wgpu-ready) and deterministic `HeadlessBackend`.

use crate::display_list::DisplayList;

/// OCP abstraction separating Astra's retained render tree from concrete GPU APIs (`wgpu`, WebGPU, etc.).
pub trait RenderBackend {
    fn begin_frame(&mut self);
    fn submit_display_list(&mut self, list: &DisplayList);
    fn present(&mut self);
    fn on_resize(&mut self, width: u32, height: u32);
    fn on_device_loss(&mut self);
}

/// Deterministic software/headless backend for tests, benchmarks, and server-side rendering.
#[derive(Debug, Default)]
pub struct HeadlessBackend {
    pub frames_presented: u64,
    pub last_command_count: usize,
    pub surface_size: (u32, u32),
    pub device_losses: u64,
}

impl RenderBackend for HeadlessBackend {
    fn begin_frame(&mut self) {
        self.last_command_count = 0;
    }

    fn submit_display_list(&mut self, list: &DisplayList) {
        self.last_command_count += list.len();
    }

    fn present(&mut self) {
        self.frames_presented += 1;
    }

    fn on_resize(&mut self, width: u32, height: u32) {
        self.surface_size = (width, height);
    }

    fn on_device_loss(&mut self) {
        self.device_losses += 1;
    }
}
