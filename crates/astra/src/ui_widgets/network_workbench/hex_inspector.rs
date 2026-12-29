//! Wireshark-style Hex / ASCII Packet Payload Inspector.

use crate::ui::{container, hstack, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{Text, View, ViewExt};

/// Stateful hex + ASCII byte inspector.
#[derive(Debug, Clone)]
pub struct HexInspectorState {
    pub title: String,
    pub bytes: Vec<u8>,
    pub bytes_per_row: usize,
    pub selected_offset: Option<usize>,
}

impl HexInspectorState {
    #[must_use]
    pub fn new(title: impl Into<String>, bytes: Vec<u8>) -> Self {
        let selected_offset = if bytes.is_empty() { None } else { Some(0) };
        Self { title: title.into(), bytes, bytes_per_row: 16, selected_offset }
    }
}

/// Formats one row of hex bytes as `(offset_hex, hex_columns, ascii_preview)`.
#[must_use]
pub fn format_hex_row(offset: usize, slice: &[u8], width: usize) -> (String, String, String) {
    let off = format!("{offset:04X}");
    let mut hex = String::with_capacity(width * 3);
    let mut ascii = String::with_capacity(width);
    for i in 0..width {
        if let Some(&b) = slice.get(i) {
            hex.push_str(&format!("{b:02X} "));
            ascii.push(if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' });
        } else {
            hex.push_str("   ");
            ascii.push(' ');
        }
    }
    (off, hex, ascii)
}

/// Renders the Wireshark-style Hex / ASCII packet payload view.
#[must_use]
pub fn hex_inspector_view(state: &HexInspectorState, theme: &ThemeTokens) -> impl View {
    let width = state.bytes_per_row.clamp(8, 16);
    let mut col = vstack(4.0).push(
        Text::new(format!("Hex / ASCII Inspector — {} ({} bytes)", state.title, state.bytes.len())).font_size(13.0),
    );

    for (row_idx, chunk) in state.bytes.chunks(width).enumerate().take(8) {
        let base = row_idx * width;
        let (off, hex, ascii) = format_hex_row(base, chunk, width);
        let row_selected = state
            .selected_offset
            .map(|sel| sel >= base && sel < base + width)
            .unwrap_or(false);
        let bg = if row_selected {
            Color::rgba(0.20, 0.34, 0.56, 0.55)
        } else {
            theme.background
        };
        col = col.push(
            container(
                hstack(12.0)
                    .push(Text::new(off).font_size(10.5))
                    .push(Text::new(hex).font_size(10.5))
                    .push(Text::new(ascii).font_size(10.5)),
            )
            .pad(4.0)
            .rounded(4.0)
            .background(bg),
        );
    }

    if let Some(off) = state.selected_offset {
        if let Some(&b) = state.bytes.get(off) {
            col = col.push(
                Text::new(format!(
                    "Offset 0x{off:04X}: u8={b}  hex=0x{b:02X}  bin={b:08b}  char='{}'",
                    if b.is_ascii_graphic() { b as char } else { '.' }
                ))
                .font_size(10.5),
            );
        }
    }

    container(col).pad(10.0).rounded(8.0).background(theme.surface)
}
