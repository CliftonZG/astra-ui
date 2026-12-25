//! 2025/2026 Rust GUI Survey benchmark app for Astra UI:
//! - Live two-way bound `TextField` with OS IME candidate-window positioning
//! - Reactive label mirroring the current input
//! - Real dynamic RGBA8 GPU texture regenerated on every keystroke via `rgba_image(...)`
//!
//! Run with:
//! `cargo run -p astra-app --example survey_bench`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

const GRID: usize = 15;
const SCALE: usize = 12;
const TEX_SIZE: usize = GRID * SCALE;
const MATRIX_TEX_ID: u64 = 900_001;

fn matrix_bit(input: &str, row: usize, col: usize) -> bool {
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

fn render_matrix_rgba(input: &str) -> Vec<u8> {
    let mut rgba = vec![0u8; TEX_SIZE * TEX_SIZE * 4];
    for r in 0..GRID {
        for c in 0..GRID {
            let px = if matrix_bit(input, r, c) {
                [240, 243, 250, 255]
            } else {
                [28, 33, 44, 255]
            };
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let i = ((r * SCALE + dy) * TEX_SIZE + (c * SCALE + dx)) * 4;
                    rgba[i..i + 4].copy_from_slice(&px);
                }
            }
        }
    }
    rgba
}

fn main() {
    let content = signal(String::from("https://astra-ui.dev"));
    let cfg = AppConfig::default()
        .title("Astra UI — Rust GUI Survey Benchmark")
        .size(460.0, 420.0);

    run_app(cfg, move || {
        let value = content.get();
        let bitmap = render_matrix_rgba(&value);
        VStack::new(14.0)
            .push(
                Text::new("Survey Benchmark (Input -> Label -> RGBA Texture)")
                    .font_size(18.0)
                    .bold(),
            )
            .push(text_field_bound("Type text (IME supported)", "survey_input", content).size(360.0, 36.0))
            .push(
                Text::new(format!("Echo ({} chars): {value}", value.chars().count()))
                    .font_size(14.0),
            )
            .push(rgba_image(MATRIX_TEX_ID, TEX_SIZE as u32, TEX_SIZE as u32, bitmap))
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
