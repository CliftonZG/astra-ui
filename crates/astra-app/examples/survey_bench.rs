//! 2025/2026 Rust GUI Survey benchmark app for Astra UI:
//! - Live `TextField` with OS IME support and dynamic candidate-window positioning
//! - Reactive label mirroring the current input
//! - Deterministic 15×15 visual matrix regenerated on every keystroke
//!
//! Run with:
//! `cargo run -p astra-app --example survey_bench`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

const GRID: usize = 15;
const CELL: f32 = 12.0;

fn matrix_bit(input: &str, row: usize, col: usize) -> bool {
    // Classic 3×3 finder corners for easy visual sanity check.
    let in_tl = row < 3 && col < 3;
    let in_tr = row < 3 && col >= GRID - 3;
    let in_bl = row >= GRID - 3 && col < 3;
    if in_tl || in_tr || in_bl {
        return true;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let mixed = hash
        .wrapping_add((row as u64).wrapping_mul(31))
        .wrapping_add((col as u64).wrapping_mul(17));
    mixed.rotate_left(((row + col) % 63) as u32) & 1 == 1
}

fn matrix_view(input: &str) -> VStack {
    let mut rows = VStack::new(2.0);
    for r in 0..GRID {
        let mut row = HStack::new(2.0);
        for c in 0..GRID {
            let color = if matrix_bit(input, r, c) {
                [0.94, 0.95, 0.98, 1.0]
            } else {
                [0.14, 0.16, 0.21, 1.0]
            };
            row = row.push(container(spacer()).size(CELL, CELL).background(color));
        }
        rows = rows.push(row);
    }
    rows
}

fn main() {
    let content = signal(String::from("https://astra-ui.dev"));
    let cfg = AppConfig::default()
        .title("Astra UI — Rust GUI Survey Benchmark")
        .size(460.0, 440.0);

    run_app(cfg, move || {
        let value = content.get();
        VStack::new(14.0)
            .push(
                Text::new("Survey Benchmark (Input -> Label -> Matrix)")
                    .font_size(18.0)
                    .bold(),
            )
            .push(text_field_bound("Type text (IME supported)", "survey_input", content).size(360.0, 36.0))
            .push(Text::new(format!("Echo ({} chars): {value}", value.chars().count())).font_size(14.0))
            .push(matrix_view(&value))
            .push(
                HStack::new(8.0)
                    .push(
                        button("Preset: Japanese")
                            .style(ButtonStyle::Secondary)
                            .on_click(move || content.set(String::from("こんにちは、アストラ！"))),
                    )
                    .push(
                        button("Reset")
                            .style(ButtonStyle::Ghost)
                            .on_click(move || content.set(String::from("https://astra-ui.dev"))),
                    ),
            )
            .pad(24.0)
    });
}
