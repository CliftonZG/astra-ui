//! Physical Paper, Editorial & Ticket Metaphors:
//! - Cover-Flow / Rolodex perspective card strip (`cover_flow_view`)
//! - Draggable corkboard sticky notes (`corkboard_notes_view`)
//! - Boarding pass / perforated receipt ticket (`paint_boarding_pass`)
//! - Two-page editorial book spread with corner page-peel (`book_spread_view`)

mod cards_notes;
mod ticket_book;

pub use cards_notes::{
    corkboard_notes_view, cover_flow_view, paint_corkboard_notes, paint_cover_flow, CorkboardSpec,
    CoverFlowItem, CoverFlowSpec, StickyNote,
};
pub use ticket_book::{
    book_spread_view, paint_boarding_pass, paint_book_spread, BoardingPassSpec, BookSpreadSpec,
};
