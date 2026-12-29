//! ANSI / VT100 escape sequence parser (SGR 16-color, 256-color, 24-bit TrueColor,
//! cursor movement, erase ops), Warp command-block runner, and scrollback search.

use super::model::{CellAttr, TermBuffer, TERM_DEFAULT_BG, TERM_DEFAULT_FG};
use astra_style_layout::Color;

const ANSI_PALETTE_16: [Color; 16] = [
    Color::rgba(0.12, 0.13, 0.16, 1.0), // 0 Black
    Color::rgba(0.92, 0.32, 0.34, 1.0), // 1 Red
    Color::rgba(0.30, 0.82, 0.48, 1.0), // 2 Green
    Color::rgba(0.95, 0.76, 0.28, 1.0), // 3 Yellow
    Color::rgba(0.32, 0.62, 0.96, 1.0), // 4 Blue
    Color::rgba(0.76, 0.44, 0.94, 1.0), // 5 Magenta
    Color::rgba(0.28, 0.82, 0.86, 1.0), // 6 Cyan
    Color::rgba(0.86, 0.88, 0.92, 1.0), // 7 White
    Color::rgba(0.42, 0.46, 0.54, 1.0), // 8 Bright Black
    Color::rgba(1.00, 0.46, 0.48, 1.0), // 9 Bright Red
    Color::rgba(0.44, 0.94, 0.62, 1.0), // 10 Bright Green
    Color::rgba(1.00, 0.88, 0.46, 1.0), // 11 Bright Yellow
    Color::rgba(0.48, 0.76, 1.00, 1.0), // 12 Bright Blue
    Color::rgba(0.88, 0.60, 1.00, 1.0), // 13 Bright Magenta
    Color::rgba(0.44, 0.94, 0.98, 1.0), // 14 Bright Cyan
    Color::rgba(1.00, 1.00, 1.00, 1.0), // 15 Bright White
];

/// Converts an xterm 256-color index into a [`Color`].
#[must_use]
pub fn ansi_256_color(idx: u8) -> Color {
    if idx < 16 {
        return ANSI_PALETTE_16[idx as usize];
    }
    if idx >= 232 {
        let gray = (8 + (idx - 232) * 10) as f32 / 255.0;
        return Color::rgba(gray, gray, gray, 1.0);
    }
    let n = idx - 16;
    let r = (n / 36) as f32 / 5.0;
    let g = ((n % 36) / 6) as f32 / 5.0;
    let b = (n % 6) as f32 / 5.0;
    Color::rgba(r, g, b, 1.0)
}

/// Feeds an ANSI/VT100-encoded UTF-8 string into `buf`, interpreting CSI & SGR codes.
pub fn feed_ansi_str(buf: &mut TermBuffer, input: &str) {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\x1b' if chars.get(i + 1) == Some(&'[') => {
                i += 2;
                let start = i;
                while i < chars.len() && !('@'..='~').contains(&chars[i]) {
                    i += 1;
                }
                if i < chars.len() {
                    let params: String = chars[start..i].iter().collect();
                    let cmd = chars[i];
                    apply_csi(buf, &params, cmd);
                    i += 1;
                }
            }
            '\n' => {
                buf.cursor_col = 0;
                buf.newline();
                i += 1;
            }
            '\r' => {
                buf.cursor_col = 0;
                i += 1;
            }
            '\t' => {
                let next_tab = ((buf.cursor_col / 4) + 1) * 4;
                while buf.cursor_col < next_tab.min(buf.cols) {
                    buf.put_char(' ');
                }
                i += 1;
            }
            '\x08' => {
                buf.cursor_col = buf.cursor_col.saturating_sub(1);
                i += 1;
            }
            ch if !ch.is_control() => {
                buf.put_char(ch);
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
}

fn apply_csi(buf: &mut TermBuffer, raw_params: &str, cmd: char) {
    let nums: Vec<u16> = if raw_params.is_empty() {
        Vec::new()
    } else {
        raw_params
            .split(';')
            .map(|p| p.parse::<u16>().unwrap_or(0))
            .collect()
    };
    let p0 = nums.first().copied().unwrap_or(1).max(1) as usize;

    match cmd {
        'm' => apply_sgr(buf, &nums),
        'A' => buf.cursor_row = buf.cursor_row.saturating_sub(p0),
        'B' => buf.cursor_row = (buf.cursor_row + p0).min(buf.rows - 1),
        'C' => buf.cursor_col = (buf.cursor_col + p0).min(buf.cols - 1),
        'D' => buf.cursor_col = buf.cursor_col.saturating_sub(p0),
        'H' | 'f' => {
            let r = nums.first().copied().unwrap_or(1).saturating_sub(1) as usize;
            let c = nums.get(1).copied().unwrap_or(1).saturating_sub(1) as usize;
            buf.cursor_row = r.min(buf.rows - 1);
            buf.cursor_col = c.min(buf.cols - 1);
        }
        'J' if nums.first().copied().unwrap_or(0) == 2 => buf.clear_screen(),
        'K' => {
            if let Some(row) = buf.screen.get_mut(buf.cursor_row) {
                for cell in &mut row[buf.cursor_col.min(buf.cols)..] {
                    *cell = super::model::TermCell::default();
                }
            }
        }
        _ => {}
    }
}

fn apply_sgr(buf: &mut TermBuffer, params: &[u16]) {
    if params.is_empty() {
        reset_sgr(buf);
        return;
    }
    let mut i = 0;
    while i < params.len() {
        match params[i] {
            0 => reset_sgr(buf),
            1 => buf.current_attr.bold = true,
            2 => buf.current_attr.dim = true,
            3 => buf.current_attr.italic = true,
            4 => buf.current_attr.underline = true,
            7 => buf.current_attr.inverse = true,
            22 => {
                buf.current_attr.bold = false;
                buf.current_attr.dim = false;
            }
            23 => buf.current_attr.italic = false,
            24 => buf.current_attr.underline = false,
            27 => buf.current_attr.inverse = false,
            30..=37 => buf.current_fg = ANSI_PALETTE_16[(params[i] - 30) as usize],
            39 => buf.current_fg = TERM_DEFAULT_FG,
            40..=47 => buf.current_bg = ANSI_PALETTE_16[(params[i] - 40) as usize],
            49 => buf.current_bg = TERM_DEFAULT_BG,
            90..=97 => buf.current_fg = ANSI_PALETTE_16[(params[i] - 90 + 8) as usize],
            100..=107 => buf.current_bg = ANSI_PALETTE_16[(params[i] - 100 + 8) as usize],
            38 | 48 => {
                let is_fg = params[i] == 38;
                match params.get(i + 1).copied() {
                    Some(5) => {
                        if let Some(&idx) = params.get(i + 2) {
                            let col = ansi_256_color(idx as u8);
                            if is_fg { buf.current_fg = col; } else { buf.current_bg = col; }
                            i += 2;
                        }
                    }
                    Some(2) => {
                        if let (Some(&r), Some(&g), Some(&b)) =
                            (params.get(i + 2), params.get(i + 3), params.get(i + 4))
                        {
                            let col = Color::from_rgb8([r as u8, g as u8, b as u8]);
                            if is_fg { buf.current_fg = col; } else { buf.current_bg = col; }
                            i += 4;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        i += 1;
    }
}

fn reset_sgr(buf: &mut TermBuffer) {
    buf.current_fg = TERM_DEFAULT_FG;
    buf.current_bg = TERM_DEFAULT_BG;
    buf.current_attr = CellAttr::default();
}

/// Appends a Warp-style command header + ANSI output into `buf` and records a [`CommandBlock`].
pub fn append_command_block(
    buf: &mut TermBuffer,
    cwd: &str,
    command: &str,
    ansi_output: &str,
    exit_code: i32,
    duration_ms: u32,
) -> u64 {
    let start_line = buf.scrollback.len() + buf.cursor_row;
    let status_ansi = if exit_code == 0 { "\x1b[32m✔\x1b[0m" } else { "\x1b[31m✘\x1b[0m" };
    let header = format!(
        "\x1b[1;36m{cwd}\x1b[0m {status_ansi} \x1b[1;37m$ {command}\x1b[0m\n"
    );
    feed_ansi_str(buf, &header);
    feed_ansi_str(buf, ansi_output);
    if !ansi_output.ends_with('\n') {
        feed_ansi_str(buf, "\n");
    }
    let end_line = buf.scrollback.len() + buf.cursor_row;
    buf.push_block(command, cwd, Some(exit_code), duration_ms, start_line, end_line)
}

/// Searches the visible screen for case-insensitive substring `query` and stores hit positions.
pub fn search_terminal_screen(buf: &mut TermBuffer, query: &str) -> usize {
    buf.search_query = query.to_string();
    buf.search_hits.clear();
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return 0;
    }
    for (r, row) in buf.screen.iter().enumerate() {
        let line: String = row.iter().map(|c| c.ch.to_ascii_lowercase()).collect();
        let mut start = 0;
        while let Some(pos) = line[start..].find(&q) {
            let col = start + pos;
            buf.search_hits.push((r, col));
            start = col + q.len();
        }
    }
    buf.search_hits.len()
}
