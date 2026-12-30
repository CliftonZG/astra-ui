//! Reuse each layer's vertex storage while keeping clip ranges in painter order.

use crate::tessellator::{DrawBatch, Vertex};
use crate::{GpuContext, ReusableVertexBuffer};
use astra_render::Rect;
use std::ops::Range;

pub(super) type ClipRange = (Option<Rect>, u32, u32);

#[derive(Default)]
pub(super) struct BatchScratch {
    pub(super) verts: Vec<Vertex>,
    pub(super) ranges: Vec<ClipRange>,
}

impl BatchScratch {
    pub(super) fn update(
        &mut self,
        batches: &[DrawBatch],
        gpu: &GpuContext,
        target: &mut ReusableVertexBuffer,
    ) {
        let changed = self.changed_vertices(batches);
        self.flatten(batches);
        target.upload_range(gpu.device(), gpu.queue(), &self.verts, changed);
    }

    // A shorter list stops drawing the old tail. Only changed or appended vertices
    // need uploading, even when a new clip splits an otherwise identical batch.
    fn changed_vertices(&self, batches: &[DrawBatch]) -> Range<usize> {
        let mut first = None;
        let mut end = 0;
        for (index, vertex) in batches.iter().flat_map(|b| &b.vertices).enumerate() {
            if self.verts.get(index).map(bytemuck::bytes_of) != Some(bytemuck::bytes_of(vertex)) {
                first.get_or_insert(index);
                end = index + 1;
            }
        }
        first.unwrap_or(0)..end
    }

    pub(super) fn flatten(&mut self, batches: &[DrawBatch]) {
        self.verts.clear();
        self.ranges.clear();
        for batch in batches {
            let start = self.verts.len() as u32;
            let count = batch.vertices.len() as u32;
            self.verts.extend_from_slice(&batch.vertices);
            self.ranges.push((batch.clip, start, count));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn only_changed_vertex_bytes_require_upload() {
        let mut scratch = BatchScratch::default();
        let mut batch = DrawBatch {
            clip: None,
            vertices: vec![Vertex::zeroed(); 6],
        };
        let single = std::slice::from_ref(&batch);
        assert_eq!(scratch.changed_vertices(single), 0..6);
        scratch.flatten(single);
        batch.clip = Some(Rect::new(0., 0., 20., 40.));
        assert!(scratch
            .changed_vertices(std::slice::from_ref(&batch))
            .is_empty());
        batch.vertices[2].pos[0] = 1.;
        batch.vertices[4].color[1] = 1.;
        assert_eq!(scratch.changed_vertices(std::slice::from_ref(&batch)), 2..5);
        scratch.flatten(std::slice::from_ref(&batch));
        assert_eq!(scratch.ranges, [(batch.clip, 0, 6)]);
        batch.vertices.truncate(3);
        assert!(scratch
            .changed_vertices(std::slice::from_ref(&batch))
            .is_empty());
    }
}
