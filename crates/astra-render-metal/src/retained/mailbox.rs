//! Type aliases binding `astra-render`'s shared coalescing mailbox to `astra-text`'s [`FontStyle`].

use astra_text::FontStyle;

pub(crate) type NodeUpdate = astra_render::NodeUpdate<FontStyle>;
pub(crate) type OverlayFrame = astra_render::OverlayFrame<FontStyle>;
pub(crate) type PresentKind = astra_render::PresentKind;
pub(crate) type StagedFrame = astra_render::StagedFrame<FontStyle>;
pub(crate) type WorkBatch = astra_render::WorkBatch<FontStyle>;
pub(crate) type Mailbox = astra_render::Mailbox<FontStyle>;
