//! Type aliases binding `astra-render`'s shared coalescing mailbox to `astra-text`'s [`FontStyle`].

use astra_text::FontStyle;

pub(super) type NodeUpdate = astra_render::NodeUpdate<FontStyle>;
pub(super) type OverlayFrame = astra_render::OverlayFrame<FontStyle>;
pub(super) type PresentKind = astra_render::PresentKind;
pub(super) type StagedFrame = astra_render::StagedFrame<FontStyle>;
pub(super) type WorkBatch = astra_render::WorkBatch<FontStyle>;
pub(super) type Mailbox = astra_render::Mailbox<FontStyle>;
