//! Live Demo: Ghostty / Warp / tmux Terminal Emulator & Split-Pane Multiplexer.
//!
//! Split panes vertically or horizontally, cycle focus, inject ANSI TrueColor
//! Warp command blocks (`cargo test`, `git status`), and highlight live
//! scrollback search matches directly in the cell grid.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_terminal`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_mux() -> TermMultiplexer {
    let mut mux = TermMultiplexer::new("astra-dev", 72, 20);
    if let Some(buf) = mux.active_buffer_mut() {
        append_command_block(
            buf,
            "~/astra-ui",
            "git log -3 --oneline",
            "\x1b[33m8ab1f94\x1b[0m feat(astra): add Video Editor (NLE) domain + live demo\n\
             \x1b[33m15d85c0\x1b[0m feat(astra): add Spreadsheet & Formula Grid domain + live demo\n\
             \x1b[33ma5db1f5\x1b[0m refactor(astra): modularize ui_widgets behind Cargo features\n",
            0,
            14,
        );
        append_command_block(
            buf,
            "~/astra-ui",
            "cargo test -p astra --lib",
            "   \x1b[1;32mCompiling\x1b[0m astra v0.1.0\n\
             \x1b[38;2;96;214;142mtest result: ok. 300 passed; 0 failed; finished in 3.2s\x1b[0m\n",
            0,
            3_210,
        );
    }

    let p2 = mux.split_active(SplitDir::Vertical, "htop — telemetry", "~/astra-ui");
    if let Some(buf) = mux.root.buffer_mut(p2) {
        append_command_block(
            buf,
            "~/astra-ui",
            "astra-bench --gpu",
            "\x1b[1;36mWGPU Backend:\x1b[0m Apple M3 Max (Metal)\n\
             \x1b[32mFrame Time:\x1b[0m   1.42 ms (p99: 2.18 ms)\n\
             \x1b[38;2;255;176;64mGlyph Atlas:\x1b[0m  18.4% used (4096x4096)\n",
            0,
            88,
        );
    }
    mux.focus_next_pane();
    mux
}

fn main() {
    let mux = Rc::new(RefCell::new(seed_mux()));
    let tick = signal(0_u64);

    let cmd_input = signal(String::new());
    let cfg = AppConfig::default()
        .title("Astra UI — Ghostty / Warp / tmux Terminal Multiplexer")
        .size(1140.0, 660.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();
        let m_draw = Rc::clone(&mux);

        let term_canvas = canvas_view("terminal_mux_live", 800.0, 470.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_mux_layout(&mut ctx, &m_draw.borrow(), &ThemeTokens::dark());
        });

        let toolbar = HStack::new(8.0)
            .push(button("Split Vertical").style(ButtonStyle::Primary).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    let mut m = mux.borrow_mut();
                    let id = m.split_active(SplitDir::Vertical, "zsh — split", "~/astra-ui");
                    if let Some(b) = m.root.buffer_mut(id) {
                        feed_ansi_str(b, "\x1b[1;35mNew vertical pane ready.\x1b[0m\n");
                    }
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Split Horizontal").style(ButtonStyle::Secondary).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    let mut m = mux.borrow_mut();
                    let id = m.split_active(SplitDir::Horizontal, "logs", "~/astra-ui");
                    if let Some(b) = m.root.buffer_mut(id) {
                        feed_ansi_str(b, "\x1b[36mStreaming live build logs...\x1b[0m\n");
                    }
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Focus Next Pane").style(ButtonStyle::Secondary).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    mux.borrow_mut().focus_next_pane();
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Run cargo clippy").style(ButtonStyle::Secondary).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    if let Some(b) = mux.borrow_mut().active_buffer_mut() {
                        append_command_block(
                            b,
                            "~/astra-ui",
                            "cargo clippy -- -D warnings",
                            "\x1b[1;32mFinished\x1b[0m dev profile — 0 warnings\n",
                            0,
                            940,
                        );
                    }
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Search \"passed\"").style(ButtonStyle::Ghost).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    if let Some(b) = mux.borrow_mut().active_buffer_mut() {
                        let next = if b.search_query == "passed" { "" } else { "passed" };
                        search_terminal_screen(b, next);
                    }
                    tick.update(|n| *n += 1);
                }
            }));

        let cmd_row = HStack::new(8.0)
            .push(text_field_bind("Type command...", cmd_input).width(320.0))
            .push(button("Run").style(ButtonStyle::Primary).on_click({
                let mux = Rc::clone(&mux);
                move || {
                    let line = cmd_input.get();
                    if !line.trim().is_empty() {
                        if let Some(b) = mux.borrow_mut().active_buffer_mut() {
                            append_command_block(
                                b,
                                "~/astra-ui",
                                &line,
                                "\x1b[32mexecuted\x1b[0m\n",
                                0,
                                12,
                            );
                        }
                        cmd_input.set(String::new());
                        tick.update(|n| *n += 1);
                    }
                }
            }));
        let m_ref = mux.borrow();
        let blocks = m_ref
            .active_buffer()
            .map(|b| b.blocks.as_slice())
            .unwrap_or(&[]);
        let blocks_rail = warp_blocks_view(blocks, &theme);
        let status_bar = tmux_status_bar_view(&m_ref, &theme);

        VStack::new(10.0)
            .push(Text::new("Terminal Emulator & Multiplexer • ANSI TrueColor • Warp Blocks • tmux Splits").font_size(15.0))
            .push(toolbar)
            .push(cmd_row)
            .push(HStack::new(14.0).push(term_canvas).push(blocks_rail))
            .push(status_bar)
            .pad(16.0)
    });
}
