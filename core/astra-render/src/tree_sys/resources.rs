//! Explicit GPU resource pooling, batched texture uploads, and device-loss recovery.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Handle to a managed GPU texture resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TextureHandle(pub u64);

/// Handle to a pooled offscreen render target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RenderTargetHandle(pub u64);

/// Pending batched upload operation submitted during frame preparation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOp {
    pub texture: TextureHandle,
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
}

#[derive(Debug, Clone)]
struct TextureMeta {
    width: u32,
    height: u32,
    byte_len: usize,
    ref_count: u32,
}

/// Manages GPU texture lifetimes, upload batching, and safe recovery after device loss.
#[derive(Debug, Default)]
pub struct ResourcePool {
    next_id: u64,
    textures: BTreeMap<TextureHandle, TextureMeta>,
    pending_uploads: Vec<UploadOp>,
    generation: u64,
}

impl ResourcePool {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a texture handle and queues an upload op.
    pub fn allocate_texture(&mut self, width: u32, height: u32, byte_len: usize) -> TextureHandle {
        self.next_id += 1;
        let handle = TextureHandle(self.next_id);
        self.textures.insert(
            handle,
            TextureMeta {
                width,
                height,
                byte_len,
                ref_count: 1,
            },
        );
        self.pending_uploads.push(UploadOp {
            texture: handle,
            width,
            height,
            byte_len,
        });
        handle
    }

    /// Increments the reference count for a live texture.
    pub fn retain(&mut self, handle: TextureHandle) {
        if let Some(meta) = self.textures.get_mut(&handle) {
            meta.ref_count += 1;
        }
    }

    /// Releases a texture handle, freeing metadata when its ref count hits zero.
    pub fn release(&mut self, handle: TextureHandle) -> bool {
        let should_remove = if let Some(meta) = self.textures.get_mut(&handle) {
            meta.ref_count = meta.ref_count.saturating_sub(1);
            meta.ref_count == 0
        } else {
            false
        };
        if should_remove {
            self.textures.remove(&handle);
            true
        } else {
            false
        }
    }

    /// Drains the batched GPU upload queue for submission to the active backend.
    pub fn drain_uploads(&mut self) -> Vec<UploadOp> {
        std::mem::take(&mut self.pending_uploads)
    }

    /// Total estimated GPU memory currently tracked in bytes.
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        self.textures.values().map(|m| m.byte_len).sum()
    }

    /// Bumps the generation epoch and re-queues all live textures after GPU device loss.
    pub fn handle_device_loss(&mut self) {
        self.generation += 1;
        self.pending_uploads.clear();
        for (&handle, meta) in &self.textures {
            self.pending_uploads.push(UploadOp {
                texture: handle,
                width: meta.width,
                height: meta.height,
                byte_len: meta.byte_len,
            });
        }
    }

    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }
}
