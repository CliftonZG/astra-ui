//! Atomic single-slot coalescing mailbox for [`super::ThreadedMetalRenderer`].

use astra_render::{DisplayList, EffectQuality, Rect};
use astra_text::FontStyle;
use std::collections::BTreeMap;

pub(crate) struct NodeUpdate {
    pub(crate) list: DisplayList,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) style: FontStyle,
}

pub(crate) struct OverlayFrame {
    pub(crate) list: DisplayList,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) style: FontStyle,
}

pub(crate) enum PresentKind {
    FullBackdrop,
    OverlayPartial(Vec<Rect>),
}

pub(crate) struct PendingFrame {
    pub(crate) overlay: Option<OverlayFrame>,
    pub(crate) present: PresentKind,
}

#[derive(Default)]
pub(crate) struct StagedFrame {
    pub(crate) clear_color: Option<[f64; 4]>,
    pub(crate) effect_quality: Option<EffectQuality>,
    pub(crate) scale_factor: Option<f64>,
    pub(crate) resize: Option<(u32, u32)>,
    pub(crate) updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub(crate) removed_backdrop_nodes: Vec<u64>,
    pub(crate) overlay: Option<OverlayFrame>,
}

pub(crate) struct WorkBatch {
    pub(crate) clear_color: Option<[f64; 4]>,
    pub(crate) effect_quality: Option<EffectQuality>,
    pub(crate) scale_factor: Option<f64>,
    pub(crate) resize: Option<(u32, u32)>,
    pub(crate) updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub(crate) removed_backdrop_nodes: Vec<u64>,
    pub(crate) pending_frame: Option<PendingFrame>,
}

#[derive(Default)]
pub(crate) struct Mailbox {
    pub(crate) clear_color: Option<[f64; 4]>,
    pub(crate) effect_quality: Option<EffectQuality>,
    pub(crate) scale_factor: Option<f64>,
    pub(crate) resize: Option<(u32, u32)>,
    pub(crate) updated_backdrop_nodes: BTreeMap<u64, NodeUpdate>,
    pub(crate) removed_backdrop_nodes: Vec<u64>,
    pub(crate) pending_frame: Option<PendingFrame>,
    pub(crate) paused: bool,
    pub(crate) shutdown: bool,
}

impl Mailbox {
    pub(crate) fn has_work(&self) -> bool {
        if self.shutdown {
            return true;
        }
        if self.paused {
            return false;
        }
        self.clear_color.is_some()
            || self.effect_quality.is_some()
            || self.scale_factor.is_some()
            || self.resize.is_some()
            || !self.updated_backdrop_nodes.is_empty()
            || !self.removed_backdrop_nodes.is_empty()
            || self.pending_frame.is_some()
    }

    pub(crate) fn apply_staged(&mut self, staged: StagedFrame, present: PresentKind) {
        if let Some(c) = staged.clear_color {
            self.clear_color = Some(c);
        }
        if let Some(q) = staged.effect_quality {
            self.effect_quality = Some(q);
        }
        if let Some(f) = staged.scale_factor {
            self.scale_factor = Some(f);
        }
        let had_resize = staged.resize.is_some();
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
        let effective = if had_resize {
            PresentKind::FullBackdrop
        } else {
            present
        };
        let merged = match (self.pending_frame.take().map(|f| f.present), effective) {
            (Some(PresentKind::FullBackdrop), _) | (_, PresentKind::FullBackdrop) => {
                PresentKind::FullBackdrop
            }
            (Some(PresentKind::OverlayPartial(mut prev)), PresentKind::OverlayPartial(next)) => {
                for r in next {
                    merge_damage_rect(&mut prev, r);
                }
                PresentKind::OverlayPartial(prev)
            }
            (None, other) => other,
        };
        self.pending_frame = Some(PendingFrame {
            overlay: staged.overlay,
            present: merged,
        });
    }

    pub(crate) fn take_batch(&mut self) -> WorkBatch {
        WorkBatch {
            clear_color: self.clear_color.take(),
            effect_quality: self.effect_quality.take(),
            scale_factor: self.scale_factor.take(),
            resize: self.resize.take(),
            updated_backdrop_nodes: std::mem::take(&mut self.updated_backdrop_nodes),
            removed_backdrop_nodes: std::mem::take(&mut self.removed_backdrop_nodes),
            pending_frame: self.pending_frame.take(),
        }
    }
}

fn merge_damage_rect(rects: &mut Vec<Rect>, mut incoming: Rect) {
    let mut i = 0;
    while i < rects.len() {
        if rects[i].intersect(incoming).is_some() {
            incoming = rects[i].union(incoming);
            rects.swap_remove(i);
            i = 0;
        } else {
            i += 1;
        }
    }
    rects.push(incoming);
}
