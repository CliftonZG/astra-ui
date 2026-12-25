//! Bounded O(1) caches for shaped text lines and pure advance-width measurements.

use crate::shaper::{FontStyle, ShapedLine};
use std::collections::HashMap;
use std::sync::Arc;

const MAX_SHAPED_ENTRIES: usize = 4096;
const MAX_WIDTH_ENTRIES: usize = 8192;

#[derive(Debug, Default)]
pub(crate) struct ShapeCache {
    lines: HashMap<(FontStyle, u16, u16, String), Arc<ShapedLine>>,
    widths: HashMap<(FontStyle, u16, String), f32>,
    pub hits: u64,
    pub misses: u64,
}

impl ShapeCache {
    pub fn get_line(
        &mut self,
        style: FontStyle,
        size_tenths: u16,
        dpi_thousandths: u16,
        text: &str,
    ) -> Option<Arc<ShapedLine>> {
        let key = (style, size_tenths, dpi_thousandths, text.to_string());
        if let Some(hit) = self.lines.get(&key) {
            self.hits += 1;
            return Some(Arc::clone(hit));
        }
        self.misses += 1;
        None
    }

    pub fn insert_line(
        &mut self,
        style: FontStyle,
        size_tenths: u16,
        dpi_thousandths: u16,
        text: &str,
        line: Arc<ShapedLine>,
    ) {
        if self.lines.len() >= MAX_SHAPED_ENTRIES {
            self.lines.clear();
        }
        self.lines.insert(
            (style, size_tenths, dpi_thousandths, text.to_string()),
            line,
        );
    }

    pub fn get_width(&self, style: FontStyle, size_tenths: u16, text: &str) -> Option<f32> {
        self.widths
            .get(&(style, size_tenths, text.to_string()))
            .copied()
    }

    pub fn insert_width(&mut self, style: FontStyle, size_tenths: u16, text: &str, width: f32) {
        if self.widths.len() >= MAX_WIDTH_ENTRIES {
            self.widths.clear();
        }
        self.widths
            .insert((style, size_tenths, text.to_string()), width);
    }

    /// Clears all cached shaped lines while leaving width measurements and stats intact.
    pub fn clear_lines(&mut self) {
        self.lines.clear();
    }
}
