//! Declarative Astra UI chrome for Terminal Emulator: tmux Status Bar & Warp Command Blocks rail.

use super::model::{CommandBlock, TermMultiplexer};
use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Renders a classic tmux-style bottom status bar showing session name, pane count,
/// active pane ID, and live search hit count.
#[must_use]
pub fn tmux_status_bar_view(mux: &TermMultiplexer, theme: &ThemeTokens) -> impl View {
    let hits = mux.active_buffer().map_or(0, |b| b.search_hits.len());
    let query = mux.active_buffer().map_or("", |b| b.search_query.as_str());
    let search_txt = if query.is_empty() {
        "Search: idle".to_string()
    } else {
        format!("Search \"{query}\": {hits} match(es)")
    };

    container(
        hstack(16.0)
            .push(
                container(Text::new(format!("[{}]", mux.session_name)).font_size(12.0))
                    .pad(5.0)
                    .rounded(4.0)
                    .background(theme.accent),
            )
            .push(Text::new(format!("Panes: {}", mux.pane_count())).font_size(12.0))
            .push(Text::new(format!("Active: #{}", mux.active_pane)).font_size(12.0))
            .push(Text::new(search_txt).font_size(12.0)),
    )
    .pad(6.0)
    .rounded(6.0)
    .background(theme.surface)
}

/// Renders a Warp-style structured Command Blocks history rail with exit-code badges.
#[must_use]
pub fn warp_blocks_view(blocks: &[CommandBlock], theme: &ThemeTokens) -> impl View {
    let mut col = vstack(6.0).push(Text::new("Warp Command Blocks").font_size(13.0));
    if blocks.is_empty() {
        col = col.push(Text::new("No commands recorded yet").font_size(11.5));
    }
    for b in blocks.iter().rev().take(6) {
        let ok = b.exit_code.unwrap_or(0) == 0;
        let badge_col = if ok {
            Color::rgba(0.22, 0.68, 0.42, 0.85)
        } else {
            Color::rgba(0.84, 0.28, 0.30, 0.85)
        };
        let code_txt = match b.exit_code {
            Some(c) => format!("exit {c}"),
            None => "running".into(),
        };
        col = col.push(
            container(
                vstack(3.0)
                    .push(Text::new(format!("$ {}", b.command)).font_size(12.0))
                    .push(
                        hstack(8.0)
                            .push(
                                container(Text::new(code_txt).font_size(10.5))
                                    .pad(3.0)
                                    .rounded(4.0)
                                    .background(badge_col),
                            )
                            .push(Text::new(format!("{}ms • {}", b.duration_ms, b.cwd)).font_size(10.5)),
                    ),
            )
            .pad(7.0)
            .rounded(6.0)
            .background(theme.background),
        );
    }
    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
