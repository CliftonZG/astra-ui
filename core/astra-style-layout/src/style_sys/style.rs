//! SwiftUI-style fluent modifiers, style cascade resolution, and dirty-tracked `StyleTree`.

use crate::tokens::{
    Color, Edges, FontWeight, Length, SelectorState, Shadow, StyleSheet, ThemeTokens,
};
use serde::{Deserialize, Serialize};

/// Content-box overflow policy. Defaults to [`Overflow::Clip`] so content never bleeds past rounded cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Overflow {
    #[default]
    Clip,
    Visible,
    Scroll,
}

/// Text wrapping policy inside bounded widths. Defaults to [`TextWrap::Word`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextWrap {
    #[default]
    Word,
    Character,
    None,
}

/// Text overflow policy when line/width limits are hit. Defaults to [`TextOverflow::Ellipsis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextOverflow {
    #[default]
    Ellipsis,
    Clip,
    Visible,
}

/// Cross-axis/content alignment hint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    Stretch,
}

/// Fluent local modifier style (overrides stylesheet cascade when set).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Style {
    pub width: Option<Length>,
    pub height: Option<Length>,
    pub padding: Option<Edges>,
    pub background: Option<Color>,
    pub foreground: Option<Color>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub corner_radius: Option<f32>,
    pub shadow: Option<Shadow>,
    pub alignment: Option<Alignment>,
    pub overflow: Option<Overflow>,
    pub text_wrap: Option<TextWrap>,
    pub text_overflow: Option<TextOverflow>,
    pub max_lines: Option<usize>,
}

impl Style {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn padding(mut self, px: f32) -> Self {
        self.padding = Some(Edges::all(px));
        self
    }

    #[must_use]
    pub fn width(mut self, len: Length) -> Self {
        self.width = Some(len);
        self
    }

    #[must_use]
    pub fn height(mut self, len: Length) -> Self {
        self.height = Some(len);
        self
    }

    #[must_use]
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    #[must_use]
    pub fn foreground(mut self, color: Color) -> Self {
        self.foreground = Some(color);
        self
    }

    #[must_use]
    pub fn font_size(mut self, pt: f32) -> Self {
        self.font_size = Some(pt);
        self
    }

    #[must_use]
    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = Some(weight);
        self
    }

    #[must_use]
    pub fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = Some(radius);
        self
    }

    #[must_use]
    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = Some(shadow);
        self
    }

    #[must_use]
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = Some(alignment);
        self
    }

    #[must_use]
    pub fn overflow(mut self, overflow: Overflow) -> Self {
        self.overflow = Some(overflow);
        self
    }

    #[must_use]
    pub fn text_wrap(mut self, text_wrap: TextWrap) -> Self {
        self.text_wrap = Some(text_wrap);
        self
    }

    #[must_use]
    pub fn text_overflow(mut self, text_overflow: TextOverflow) -> Self {
        self.text_overflow = Some(text_overflow);
        self
    }

    #[must_use]
    pub fn max_lines(mut self, max_lines: usize) -> Self {
        self.max_lines = Some(max_lines);
        self
    }
}

/// Fully resolved visual style for a node after theme + stylesheet + modifier cascade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComputedStyle {
    pub width: Length,
    pub height: Length,
    pub padding: Edges,
    pub background: Color,
    pub foreground: Color,
    pub font_size: f32,
    pub font_weight: FontWeight,
    pub corner_radius: f32,
    pub shadow: Shadow,
    pub alignment: Alignment,
    pub overflow: Overflow,
    pub text_wrap: TextWrap,
    pub text_overflow: TextOverflow,
    pub max_lines: Option<usize>,
}

impl ComputedStyle {
    /// Resolves `theme -> stylesheet classes (state) -> inline modifier`.
    #[must_use]
    pub fn resolve(
        theme: &ThemeTokens,
        sheet: &StyleSheet,
        classes: &[String],
        state: SelectorState,
        inline: &Style,
    ) -> Self {
        let mut out = Self {
            width: Length::Auto,
            height: Length::Auto,
            padding: Edges::default(),
            background: Color::TRANSPARENT,
            foreground: theme.foreground,
            font_size: theme.default_font_size,
            font_weight: FontWeight::Regular,
            corner_radius: 0.0,
            shadow: Shadow::None,
            alignment: Alignment::Start,
            overflow: Overflow::Clip,
            text_wrap: TextWrap::Word,
            text_overflow: TextOverflow::Ellipsis,
            max_lines: None,
        };

        for cls in classes {
            for rule in &sheet.rules {
                if rule.class_name != *cls {
                    continue;
                }
                if rule.state != SelectorState::Normal && rule.state != state {
                    continue;
                }
                for (k, v) in &rule.declarations {
                    apply_css_decl(&mut out, k, v);
                }
            }
        }

        if let Some(w) = inline.width {
            out.width = w;
        }
        if let Some(h) = inline.height {
            out.height = h;
        }
        if let Some(p) = inline.padding {
            out.padding = p;
        }
        if let Some(bg) = inline.background {
            out.background = bg;
        }
        if let Some(fg) = inline.foreground {
            out.foreground = fg;
        }
        if let Some(fs) = inline.font_size {
            out.font_size = fs;
        }
        if let Some(fw) = inline.font_weight {
            out.font_weight = fw;
        }
        if let Some(cr) = inline.corner_radius {
            out.corner_radius = cr;
        }
        if let Some(sh) = inline.shadow {
            out.shadow = sh;
        }
        if let Some(al) = inline.alignment {
            out.alignment = al;
        }
        if let Some(ov) = inline.overflow {
            out.overflow = ov;
        }
        if let Some(tw) = inline.text_wrap {
            out.text_wrap = tw;
        }
        if let Some(to) = inline.text_overflow {
            out.text_overflow = to;
        }
        if let Some(ml) = inline.max_lines {
            out.max_lines = Some(ml);
        }
        out
    }
}

fn apply_css_decl(style: &mut ComputedStyle, key: &str, value: &str) {
    match key {
        "background" => {
            if let Some(c) = Color::from_hex(value) {
                style.background = c;
            }
        }
        "color" => {
            if let Some(c) = Color::from_hex(value) {
                style.foreground = c;
            } else if value.eq_ignore_ascii_case("white") {
                style.foreground = Color::WHITE;
            }
        }
        "border-radius" => {
            if let Ok(px) = value.trim_end_matches("px").parse::<f32>() {
                style.corner_radius = px;
            }
        }
        "font-size" => {
            if let Ok(px) = value.trim_end_matches("px").parse::<f32>() {
                style.font_size = px;
            }
        }
        "padding" => {
            if let Ok(px) = value.trim_end_matches("px").parse::<f32>() {
                style.padding = Edges::all(px);
            }
        }
        "overflow" => match value {
            "visible" => style.overflow = Overflow::Visible,
            "clip" | "hidden" => style.overflow = Overflow::Clip,
            "scroll" | "auto" => style.overflow = Overflow::Scroll,
            _ => {}
        },
        "white-space" => match value {
            "nowrap" | "pre" => style.text_wrap = TextWrap::None,
            "normal" | "pre-wrap" => style.text_wrap = TextWrap::Word,
            _ => {}
        },
        "text-overflow" => match value {
            "ellipsis" => style.text_overflow = TextOverflow::Ellipsis,
            "clip" => style.text_overflow = TextOverflow::Clip,
            _ => {}
        },
        _ => {}
    }
}

/// Statistics emitted by [`StyleTree::recalculate_dirty`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StyleStats {
    pub recalculated: usize,
    pub cached: usize,
}

#[derive(Debug, Clone)]
struct StyleEntry {
    classes: Vec<String>,
    state: SelectorState,
    inline: Style,
    dirty: bool,
    computed: Option<ComputedStyle>,
}

/// Retained style tree that recalculates only nodes marked dirty.
#[derive(Debug, Clone, Default)]
pub struct StyleTree {
    entries: crate::layout_sys::dense_map::DenseIdMap<StyleEntry>,
    dirty_ids: Vec<u64>,
}

impl StyleTree {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears all entries while keeping backing allocations warm for full remounts.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.dirty_ids.clear();
    }

    /// Release computed style and selector state for an unmounted node.
    pub fn remove(&mut self, id: u64) -> bool {
        self.entries.remove(&id).is_some()
    }

    pub fn upsert(&mut self, id: u64, classes: Vec<String>, state: SelectorState, inline: Style) {
        let was_dirty = self.entries.get(&id).is_some_and(|e| e.dirty);
        if !was_dirty {
            self.dirty_ids.push(id);
        }
        self.entries.insert(
            id,
            StyleEntry {
                classes,
                state,
                inline,
                dirty: true,
                computed: None,
            },
        );
    }

    pub fn mark_dirty(&mut self, id: u64) {
        if let Some(entry) = self.entries.get_mut(&id) {
            if !entry.dirty {
                entry.dirty = true;
                self.dirty_ids.push(id);
            }
        }
    }

    pub fn mark_all_dirty(&mut self) {
        self.dirty_ids.clear();
        for (id, entry) in self.entries.iter_mut() {
            entry.dirty = true;
            self.dirty_ids.push(id);
        }
    }

    pub fn set_state(&mut self, id: u64, state: SelectorState) {
        if let Some(entry) = self.entries.get_mut(&id) {
            if entry.state != state {
                entry.state = state;
                if !entry.dirty {
                    entry.dirty = true;
                    self.dirty_ids.push(id);
                }
            }
        }
    }

    /// Recomputes only dirty entries in O(dirty), returning cache reuse statistics.
    pub fn recalculate_dirty(&mut self, theme: &ThemeTokens, sheet: &StyleSheet) -> StyleStats {
        if self.dirty_ids.is_empty() {
            return StyleStats {
                recalculated: 0,
                cached: self.entries.len(),
            };
        }
        let mut dirty = std::mem::take(&mut self.dirty_ids);
        let mut recalculated = 0usize;
        for &id in &dirty {
            if let Some(entry) = self.entries.get_mut(&id) {
                if entry.dirty || entry.computed.is_none() {
                    entry.computed = Some(ComputedStyle::resolve(
                        theme,
                        sheet,
                        &entry.classes,
                        entry.state,
                        &entry.inline,
                    ));
                    entry.dirty = false;
                    recalculated += 1;
                }
            }
        }
        dirty.clear();
        self.dirty_ids = dirty;
        StyleStats {
            recalculated,
            cached: self.entries.len().saturating_sub(recalculated),
        }
    }

    #[must_use]
    pub fn computed(&self, id: u64) -> Option<&ComputedStyle> {
        self.entries.get(&id).and_then(|e| e.computed.as_ref())
    }
}
