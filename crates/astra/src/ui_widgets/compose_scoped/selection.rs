use super::LOCAL_SELECTION_ENABLED;
use crate::ui_widgets::ui::container;
use astra_widgets::View;

/// Multi-block character selection range spanning from `(start_node, start_char)` to
/// `(end_node, end_char)` in character (Unicode scalar value) indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub start_node: u64,
    pub start_char: usize,
    pub end_node: u64,
    pub end_char: usize,
}

/// Single registered text block inside a [`SelectionScope`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionBlock {
    pub id: u64,
    pub text: String,
    pub selectable: bool,
}

/// Multi-block text selection coordinator inspired by Jetpack Compose `SelectionContainer`
/// and `DisableSelection`.
///
/// Tracks ordered text blocks, respects per-block `selectable` flags (skipping disabled
/// blocks during extraction and `select_all`), and performs Unicode-safe character slicing.
#[derive(Debug, Clone, Default)]
pub struct SelectionScope {
    blocks: Vec<SelectionBlock>,
    range: Option<SelectionRange>,
}

impl SelectionScope {
    /// Creates an empty [`SelectionScope`] with no registered blocks or active selection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a text block in document order, or updates it in place if `id` is already
    /// registered.
    pub fn register_block(&mut self, id: u64, text: impl Into<String>, selectable: bool) {
        let text = text.into();
        if let Some(existing) = self.blocks.iter_mut().find(|b| b.id == id) {
            existing.text = text;
            existing.selectable = selectable;
        } else {
            self.blocks.push(SelectionBlock {
                id,
                text,
                selectable,
            });
        }
    }

    /// Sets the active [`SelectionRange`].
    pub fn set_range(&mut self, range: SelectionRange) {
        self.range = Some(range);
    }

    /// Returns the active [`SelectionRange`], if any.
    #[must_use]
    pub const fn range(&self) -> Option<SelectionRange> {
        self.range
    }

    /// Returns the registered blocks in document order.
    #[must_use]
    pub fn blocks(&self) -> &[SelectionBlock] {
        &self.blocks
    }

    /// Selects from the start of the first selectable block to the end of the last
    /// selectable block. Clears selection if no selectable blocks exist.
    pub fn select_all(&mut self) {
        let first = self.blocks.iter().find(|b| b.selectable);
        let last = self.blocks.iter().rev().find(|b| b.selectable);
        self.range = match (first, last) {
            (Some(f), Some(l)) => Some(SelectionRange {
                start_node: f.id,
                start_char: 0,
                end_node: l.id,
                end_char: l.text.chars().count(),
            }),
            _ => None,
        };
    }

    /// Clears the active selection while retaining registered blocks.
    pub fn clear(&mut self) {
        self.range = None;
    }

    /// Extracts the currently selected text across all selectable blocks in the active
    /// [`SelectionRange`], skipping any blocks with `selectable == false` and joining
    /// distinct blocks with `'\n'`.
    ///
    /// Handles both forward and backward (reverse-drag) ranges and clamps character
    /// offsets safely at Unicode scalar boundaries.
    #[must_use]
    pub fn selected_text(&self) -> String {
        let Some(range) = self.range else {
            return String::new();
        };

        let Some(start_idx) = self.blocks.iter().position(|b| b.id == range.start_node) else {
            return String::new();
        };
        let Some(end_idx) = self.blocks.iter().position(|b| b.id == range.end_node) else {
            return String::new();
        };

        let (lo_idx, lo_char, hi_idx, hi_char) = if start_idx < end_idx
            || (start_idx == end_idx && range.start_char <= range.end_char)
        {
            (start_idx, range.start_char, end_idx, range.end_char)
        } else {
            (end_idx, range.end_char, start_idx, range.start_char)
        };

        let mut parts: Vec<String> = Vec::new();
        for (idx, block) in self.blocks[lo_idx..=hi_idx].iter().enumerate() {
            if !block.selectable {
                continue;
            }
            let abs_idx = lo_idx + idx;
            let char_len = block.text.chars().count();

            let slice: String = if lo_idx == hi_idx {
                let s = lo_char.min(char_len);
                let e = hi_char.min(char_len);
                block.text.chars().skip(s).take(e.saturating_sub(s)).collect()
            } else if abs_idx == lo_idx {
                let s = lo_char.min(char_len);
                block.text.chars().skip(s).collect()
            } else if abs_idx == hi_idx {
                let e = hi_char.min(char_len);
                block.text.chars().take(e).collect()
            } else {
                block.text.clone()
            };

            parts.push(slice);
        }

        parts.join("\n")
    }
}

/// Returns `true` when the current builder call is inside an active [`selection_container`]
/// and not shadowed by [`disable_selection`].
#[must_use]
pub fn is_selection_enabled() -> bool {
    LOCAL_SELECTION_ENABLED.current()
}

/// Declarative `SelectionContainer` wrapper that enables text selection (`is_selection_enabled() == true`)
/// for all descendants built inside `child`.
#[must_use]
pub fn selection_container<V: View>(child: impl FnOnce() -> V) -> impl View {
    let child_node = LOCAL_SELECTION_ENABLED.provide(true, || {
        let mut temp_id = 10_000;
        child().into_node(&mut temp_id)
    });
    container(child_node)
}

/// Declarative `DisableSelection` wrapper that opts descendants built inside `child` out
/// of an enclosing [`selection_container`] (`is_selection_enabled() == false`).
#[must_use]
pub fn disable_selection<V: View>(child: impl FnOnce() -> V) -> impl View {
    let child_node = LOCAL_SELECTION_ENABLED.provide(false, || {
        let mut temp_id = 10_000;
        child().into_node(&mut temp_id)
    });
    container(child_node)
}

