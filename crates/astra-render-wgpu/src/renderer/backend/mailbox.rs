//! Single-slot coalescing frame mailbox and atomic UI-side staging for [`super::ThreadedWgpuRenderer`].

use astra_render::{DisplayList, EffectQuality, Rect};
use astra_text::FontStyle;
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct NodeUpdate {
    pub list: DisplayList,
    pub width: f32,
    pub height: f32,
    pub style: FontStyle,
}

#[derive(Clone)]
pub(super) struct OverlayFrame {
    pub list: DisplayList,
    pub width: f32,
    pub height: f32,
    pub style: FontStyle,
}

#[derive(Clone)]
pub(super) enum PresentKind {
    FullBackdrop,
    OverlayPartial(Vec<Rect>),
}

#[derive(Clone)]
pub(super) struct PendingFrame {
    pub overlay: Option<OverlayFrame>,
    pub present: PresentKind,
}

#[derive(Default)]
pub(super) struct StagedFrame {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub overlay: Option<OverlayFrame>,
}

#[derive(Default)]
pub(super) struct Mailbox {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub pending_frame: Option<PendingFrame>,
    pub paused: bool,
    pub shutdown: bool,
}

pub(super) struct WorkBatch {
    pub clear_color: Option<[f64; 4]>,
    pub effect_quality: Option<EffectQuality>,
    pub scale_factor: Option<f64>,
    pub resize: Option<(u32, u32)>,
    pub removed_backdrop_nodes: Vec<u64>,
    pub updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub pending_frame: Option<PendingFrame>,
}

impl Mailbox {
    pub(super) fn has_work(&self) -> bool {
        self.shutdown
            || (!self.paused
                && (self.clear_color.is_some()
                    || self.effect_quality.is_some()
                    || self.scale_factor.is_some()
                    || self.resize.is_some()
                    || !self.removed_backdrop_nodes.is_empty()
                    || !self.updated_backdrop_nodes.is_empty()
                    || self.pending_frame.is_some()))
    }

    /// Merges a new present request into the single-slot mailbox without ever downgrading
    /// an unpresented `FullBackdrop` into `OverlayPartial` or double-blending overlapping rects.
    pub(super) fn merge_present(&mut self, overlay: Option<OverlayFrame>, present: PresentKind) {
        let next_present = match (self.pending_frame.take().map(|p| p.present), present) {
            (Some(PresentKind::FullBackdrop), _) | (_, PresentKind::FullBackdrop) => {
                PresentKind::FullBackdrop
            }
            (Some(PresentKind::OverlayPartial(mut prev)), PresentKind::OverlayPartial(next)) => {
                for r in next {
                    merge_damage_rect(&mut prev, r);
                }
                PresentKind::OverlayPartial(prev)
            }
            (None, PresentKind::OverlayPartial(next)) => {
                let mut merged = Vec::with_capacity(next.len());
                for r in next {
                    merge_damage_rect(&mut merged, r);
                }
                PresentKind::OverlayPartial(merged)
            }
        };
        self.pending_frame = Some(PendingFrame {
            overlay,
            present: next_present,
        });
    }

    /// Commits a complete UI-staged frame atomically so the worker never observes a resize
    /// mismatched with half-updated backdrop nodes.
    pub(super) fn apply_staged(&mut self, staged: StagedFrame, present: PresentKind) {
        if let Some(c) = staged.clear_color {
            self.clear_color = Some(c);
        }
        if let Some(q) = staged.effect_quality {
            self.effect_quality = Some(q);
        }
        if let Some(s) = staged.scale_factor {
            self.scale_factor = Some(s);
        }
        if let Some(r) = staged.resize {
            self.resize = Some(r);
        }
        for id in staged.removed_backdrop_nodes {
            self.updated_backdrop_nodes.remove(&id);
            self.removed_backdrop_nodes.push(id);
        }
        for (id, upd) in staged.updated_backdrop_nodes {
            self.updated_backdrop_nodes.insert(id, upd);
        }
        let effective = if self.resize.is_some()
            || !self.updated_backdrop_nodes.is_empty()
            || !self.removed_backdrop_nodes.is_empty()
        {
            PresentKind::FullBackdrop
        } else {
            present
        };
        self.merge_present(staged.overlay, effective);
    }

    pub(super) fn take_batch(&mut self) -> WorkBatch {
        WorkBatch {
            clear_color: self.clear_color.take(),
            effect_quality: self.effect_quality.take(),
            scale_factor: self.scale_factor.take(),
            resize: self.resize.take(),
            removed_backdrop_nodes: std::mem::take(&mut self.removed_backdrop_nodes),
            updated_backdrop_nodes: std::mem::take(&mut self.updated_backdrop_nodes),
            pending_frame: self.pending_frame.take(),
        }
    }
}

fn merge_damage_rect(rects: &mut Vec<Rect>, mut incoming: Rect) {
    if incoming.width <= 0.0 || incoming.height <= 0.0 {
        return;
    }
    let mut i = 0;
    while i < rects.len() {
        if rects[i].intersect(incoming).is_some() {
            incoming = rects[i].union(incoming);
            rects.swap_remove(i);
        } else {
            i += 1;
        }
    }
    rects.push(incoming);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailbox_never_downgrades_full_backdrop_to_overlay_partial() {
        let mut mb = Mailbox::default();
        mb.merge_present(None, PresentKind::FullBackdrop);
        mb.merge_present(
            None,
            PresentKind::OverlayPartial(vec![Rect::new(0.0, 0.0, 100.0, 4.0)]),
        );
        let batch = mb.take_batch();
        assert!(matches!(
            batch.pending_frame.map(|f| f.present),
            Some(PresentKind::FullBackdrop)
        ));
    }

    #[test]
    fn mailbox_unions_consecutive_overlay_partial_damage_rects() {
        let mut mb = Mailbox::default();
        let r1 = Rect::new(0.0, 0.0, 100.0, 4.0);
        let r2 = Rect::new(20.0, 50.0, 80.0, 12.0);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1, r2]));
        let batch = mb.take_batch();
        match batch.pending_frame.map(|f| f.present) {
            Some(PresentKind::OverlayPartial(rects)) => assert_eq!(rects, vec![r1, r2]),
            _ => panic!("expected merged OverlayPartial"),
        }
    }

    #[test]
    fn mailbox_collapses_overlapping_overlay_damage_to_prevent_double_blend() {
        let mut mb = Mailbox::default();
        let r1 = Rect::new(0.0, 40.0, 1440.0, 2.0);
        let r2 = Rect::new(100.0, 40.0, 400.0, 2.0);
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r1]));
        mb.merge_present(None, PresentKind::OverlayPartial(vec![r2]));
        let batch = mb.take_batch();
        match batch.pending_frame.map(|f| f.present) {
            Some(PresentKind::OverlayPartial(rects)) => assert_eq!(rects, vec![r1]),
            _ => panic!("expected single collapsed OverlayPartial rect"),
        }
    }

    #[test]
    fn mailbox_coalesces_repeated_node_updates_to_latest() {
        let mut mb = Mailbox::default();
        mb.updated_backdrop_nodes.insert(
            4,
            NodeUpdate {
                list: DisplayList::new(),
                width: 800.0,
                height: 600.0,
                style: FontStyle::Sans,
            },
        );
        mb.updated_backdrop_nodes.insert(
            4,
            NodeUpdate {
                list: DisplayList::new(),
                width: 1440.0,
                height: 900.0,
                style: FontStyle::Sans,
            },
        );
        let batch = mb.take_batch();
        assert_eq!(batch.updated_backdrop_nodes.len(), 1);
        assert_eq!(batch.updated_backdrop_nodes[&4].width, 1440.0);
    }

    #[test]
    fn staged_resize_commits_atomically_and_promotes_to_full_backdrop() {
        let mut mb = Mailbox::default();
        let mut staged = StagedFrame {
            resize: Some((1920, 1080)),
            ..StagedFrame::default()
        };
        staged.updated_backdrop_nodes.insert(
            1,
            NodeUpdate {
                list: DisplayList::new(),
                width: 960.0,
                height: 540.0,
                style: FontStyle::Sans,
            },
        );
        mb.apply_staged(
            staged,
            PresentKind::OverlayPartial(vec![Rect::new(0.0, 0.0, 10.0, 10.0)]),
        );
        let batch = mb.take_batch();
        assert_eq!(batch.resize, Some((1920, 1080)));
        assert_eq!(batch.updated_backdrop_nodes.len(), 1);
        assert!(matches!(
            batch.pending_frame.map(|f| f.present),
            Some(PresentKind::FullBackdrop)
        ));
    }
}
