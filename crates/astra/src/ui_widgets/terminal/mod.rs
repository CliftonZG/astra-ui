//! Terminal Emulator & Multiplexer Suite (Ghostty / Warp / tmux).
//!
//! Provides a cell-grid [`TermBuffer`] with scrollback, an ANSI/VT100 escape
//! sequence parser (16-color, 256-color, 24-bit TrueColor, cursor/erase CSI),
//! Warp-style [`CommandBlock`]s, screen search, a tmux-style binary split-pane
//! [`TermMultiplexer`], and GPU canvas rendering.

pub mod ansi;
pub mod model;
pub mod render;
pub mod views;

pub use ansi::{ansi_256_color, append_command_block, feed_ansi_str, search_terminal_screen};
pub use model::{
    CellAttr, CommandBlock, PaneNode, SplitDir, TermBuffer, TermCell, TermMultiplexer,
    TERM_DEFAULT_BG, TERM_DEFAULT_FG,
};
pub use render::{
    hit_test_terminal_cell, paint_mux_layout, paint_terminal_buffer, CELL_H, CELL_W,
};
pub use views::{tmux_status_bar_view, warp_blocks_view};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::{Color, ThemeTokens};

    #[test]
    fn ansi_sgr_truecolor_and_cursor_ops_work() {
        let mut buf = TermBuffer::new(40, 8);
        feed_ansi_str(&mut buf, "\x1b[1;38;2;255;128;64mHello\x1b[0m World");
        assert_eq!(buf.row_text(0), "Hello World");
        assert!(buf.screen[0][0].attr.bold);
        assert_eq!(buf.screen[0][0].fg, Color::from_rgb8([255, 128, 64]));
        assert!(!buf.screen[0][6].attr.bold);

        feed_ansi_str(&mut buf, "\x1b[2;1HLineTwo");
        assert_eq!(buf.row_text(1), "LineTwo");
    }

    #[test]
    fn command_block_and_search_work() {
        let mut buf = TermBuffer::new(60, 12);
        append_command_block(
            &mut buf,
            "~/astra-ui",
            "cargo test",
            "\x1b[32mok. 297 passed; 0 failed\x1b[0m",
            0,
            1_420,
        );
        assert_eq!(buf.blocks.len(), 1);
        assert_eq!(buf.blocks[0].exit_code, Some(0));
        let hits = search_terminal_screen(&mut buf, "passed");
        assert_eq!(hits, 1);
    }

    #[test]
    fn mux_split_focus_and_paint_work() {
        let mut mux = TermMultiplexer::new("dev", 60, 16);
        let p2 = mux.split_active(SplitDir::Vertical, "cargo watch", "~/astra-ui");
        assert_eq!(mux.pane_count(), 2);
        assert_eq!(mux.active_pane, p2);
        assert_eq!(mux.focus_next_pane(), 1);

        let rect = Rect::new(0.0, 0.0, 800.0, 420.0);
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_mux_layout(&mut ctx, &mux, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
        assert_eq!(
            hit_test_terminal_cell(mux.active_buffer().unwrap(), 10.0, 8.0, rect),
            Some((0, 0))
        );
    }
}
