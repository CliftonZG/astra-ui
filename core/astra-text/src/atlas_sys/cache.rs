//! Bounded O(1) caches for shaped text lines and pure advance-width measurements.

use crate::shaper::{FontStyle, ShapedLine};
use std::borrow::Borrow;
use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

const MAX_SHAPED_ENTRIES: usize = 4096;
const MAX_WIDTH_ENTRIES: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LineKey {
    style: FontStyle,
    size_tenths: u16,
    dpi_thousandths: u16,
    text: Box<str>,
}

trait LineKeyView {
    fn as_tuple(&self) -> (FontStyle, u16, u16, &str);
}

impl LineKeyView for LineKey {
    fn as_tuple(&self) -> (FontStyle, u16, u16, &str) {
        (self.style, self.size_tenths, self.dpi_thousandths, &self.text)
    }
}

struct BorrowedLineKey<'a>(FontStyle, u16, u16, &'a str);

impl LineKeyView for BorrowedLineKey<'_> {
    fn as_tuple(&self) -> (FontStyle, u16, u16, &str) {
        (self.0, self.1, self.2, self.3)
    }
}

impl PartialEq for dyn LineKeyView + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.as_tuple() == other.as_tuple()
    }
}

impl Eq for dyn LineKeyView + '_ {}

impl Hash for dyn LineKeyView + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (style, size, dpi, text) = self.as_tuple();
        style.hash(state);
        size.hash(state);
        dpi.hash(state);
        text.hash(state);
    }
}

impl<'a> Borrow<dyn LineKeyView + 'a> for LineKey {
    fn borrow(&self) -> &(dyn LineKeyView + 'a) {
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct WidthKey {
    style: FontStyle,
    size_tenths: u16,
    text: Box<str>,
}

trait WidthKeyView {
    fn as_tuple(&self) -> (FontStyle, u16, &str);
}

impl WidthKeyView for WidthKey {
    fn as_tuple(&self) -> (FontStyle, u16, &str) {
        (self.style, self.size_tenths, &self.text)
    }
}

struct BorrowedWidthKey<'a>(FontStyle, u16, &'a str);

impl WidthKeyView for BorrowedWidthKey<'_> {
    fn as_tuple(&self) -> (FontStyle, u16, &str) {
        (self.0, self.1, self.2)
    }
}

impl PartialEq for dyn WidthKeyView + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.as_tuple() == other.as_tuple()
    }
}

impl Eq for dyn WidthKeyView + '_ {}

impl Hash for dyn WidthKeyView + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let (style, size, text) = self.as_tuple();
        style.hash(state);
        size.hash(state);
        text.hash(state);
    }
}

impl<'a> Borrow<dyn WidthKeyView + 'a> for WidthKey {
    fn borrow(&self) -> &(dyn WidthKeyView + 'a) {
        self
    }
}

#[derive(Debug, Default)]
pub(crate) struct ShapeCache {
    lines: HashMap<LineKey, (Arc<ShapedLine>, u64)>,
    widths: HashMap<WidthKey, (f32, Cell<u64>)>,
    clock: Cell<u64>,
    pub hits: u64,
    pub misses: u64,
}

impl ShapeCache {
    fn tick(&self) -> u64 {
        let next = self.clock.get().wrapping_add(1);
        self.clock.set(next);
        next
    }

    pub fn get_line(
        &mut self,
        style: FontStyle,
        size_tenths: u16,
        dpi_thousandths: u16,
        text: &str,
    ) -> Option<Arc<ShapedLine>> {
        let lookup = BorrowedLineKey(style, size_tenths, dpi_thousandths, text);
        let stamp = self.tick();
        if let Some((hit, last_used)) = self.lines.get_mut(&lookup as &dyn LineKeyView) {
            *last_used = stamp;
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
            // Evict the coldest half instead of nuking hot static UI/code lines all at once.
            let mut stamps: Vec<u64> = self.lines.values().map(|(_, s)| *s).collect();
            let mid = stamps.len() / 2;
            let (_, cutoff, _) = stamps.select_nth_unstable(mid);
            let cutoff = *cutoff;
            self.lines.retain(|_, (_, s)| *s >= cutoff);
            if self.lines.len() >= MAX_SHAPED_ENTRIES {
                self.lines.clear();
            }
        }
        let stamp = self.tick();
        self.lines.insert(
            LineKey {
                style,
                size_tenths,
                dpi_thousandths,
                text: Box::from(text),
            },
            (line, stamp),
        );
    }

    pub fn get_width(&self, style: FontStyle, size_tenths: u16, text: &str) -> Option<f32> {
        let lookup = BorrowedWidthKey(style, size_tenths, text);
        let (w, last_used) = self.widths.get(&lookup as &dyn WidthKeyView)?;
        last_used.set(self.tick());
        Some(*w)
    }

    pub fn insert_width(&mut self, style: FontStyle, size_tenths: u16, text: &str, width: f32) {
        if self.widths.len() >= MAX_WIDTH_ENTRIES {
            let mut stamps: Vec<u64> = self.widths.values().map(|(_, s)| s.get()).collect();
            let mid = stamps.len() / 2;
            let (_, cutoff, _) = stamps.select_nth_unstable(mid);
            let cutoff = *cutoff;
            self.widths.retain(|_, (_, s)| s.get() >= cutoff);
            if self.widths.len() >= MAX_WIDTH_ENTRIES {
                self.widths.clear();
            }
        }
        let stamp = self.tick();
        self.widths.insert(
            WidthKey {
                style,
                size_tenths,
                text: Box::from(text),
            },
            (width, Cell::new(stamp)),
        );
    }

    /// Clears all cached shaped lines while leaving width measurements and stats intact.
    pub fn clear_lines(&mut self) {
        self.lines.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_preserves_hot_lines_under_streaming_flood() {
        let mut cache = ShapeCache::default();
        let line = Arc::new(ShapedLine::default());
        cache.insert_line(FontStyle::Mono, 140, 2000, "hot_ui_label", Arc::clone(&line));

        for i in 0..MAX_SHAPED_ENTRIES {
            // Periodically touch the hot line so it stays warmer than streaming entries.
            if i % 512 == 0 {
                let _ = cache.get_line(FontStyle::Mono, 140, 2000, "hot_ui_label");
            }
            let stream = format!("log_line_{i}");
            cache.insert_line(FontStyle::Mono, 140, 2000, &stream, Arc::clone(&line));
        }

        assert!(
            cache
                .get_line(FontStyle::Mono, 140, 2000, "hot_ui_label")
                .is_some(),
            "hot line must survive streaming cache pressure"
        );
        assert!(cache.lines.len() <= MAX_SHAPED_ENTRIES);
    }
}
