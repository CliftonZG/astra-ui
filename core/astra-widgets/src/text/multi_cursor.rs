//! Multi-cursor selection set for simultaneous edits inside text editors and code views.

/// A single caret/selection span expressed as UTF-8 byte offsets into a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorSpan {
    pub anchor: usize,
    pub head: usize,
}

impl CursorSpan {
    #[must_use]
    pub const fn collapsed(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    #[must_use]
    pub const fn range(self) -> (usize, usize) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }
}

/// Ordered, non-overlapping collection of active cursors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiCursorSet {
    spans: Vec<CursorSpan>,
}

impl MultiCursorSet {
    #[must_use]
    pub fn single(pos: usize) -> Self {
        Self {
            spans: vec![CursorSpan::collapsed(pos)],
        }
    }

    /// Adds a cursor span and merges any overlapping/adjacent spans cleanly.
    pub fn add(&mut self, span: CursorSpan) {
        self.spans.push(span);
        self.normalize();
    }

    /// Keeps only the primary cursor (first span).
    pub fn collapse_to_primary(&mut self) {
        if let Some(first) = self.spans.first().copied() {
            self.spans.clear();
            self.spans.push(first);
        }
    }

    /// Returns the normalized active cursor spans in ascending byte order.
    #[must_use]
    pub fn spans(&self) -> &[CursorSpan] {
        &self.spans
    }

    /// Applies `insert` simultaneously across all cursors, updating offsets accurately.
    pub fn apply_insert(&mut self, buffer: &mut String, insert: &str) {
        let mut sorted = self.spans.clone();
        sorted.sort_by_key(|s| std::cmp::Reverse(s.range().0));
        for span in &sorted {
            let (start, end) = span.range();
            let s = start.min(buffer.len());
            let e = end.min(buffer.len());
            if buffer.is_char_boundary(s) && buffer.is_char_boundary(e) {
                buffer.replace_range(s..e, insert);
            }
        }
        let mut delta = 0isize;
        let insert_len = insert.len() as isize;
        for span in &mut self.spans {
            let (start, end) = span.range();
            let new_pos = (start as isize + delta + insert_len).max(0) as usize;
            delta += insert_len - (end as isize - start as isize);
            *span = CursorSpan::collapsed(new_pos);
        }
    }

    fn normalize(&mut self) {
        self.spans.sort_by_key(|s| s.range());
        let mut merged: Vec<CursorSpan> = Vec::with_capacity(self.spans.len());
        for span in self.spans.drain(..) {
            let (start, end) = span.range();
            if let Some(last) = merged.last_mut() {
                let (ls, le) = last.range();
                if start <= le {
                    *last = CursorSpan {
                        anchor: ls,
                        head: le.max(end),
                    };
                    continue;
                }
            }
            merged.push(span);
        }
        self.spans = merged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_cursor_inserts_simultaneously_and_merges_overlaps() {
        let mut buf = "foo bar foo".to_owned();
        let mut cursors = MultiCursorSet::single(0);
        cursors.add(CursorSpan::collapsed(4));
        cursors.add(CursorSpan::collapsed(8));
        cursors.apply_insert(&mut buf, ">");
        assert_eq!(buf, ">foo >bar >foo");
        assert_eq!(cursors.spans()[0].head, 1);
        assert_eq!(cursors.spans()[1].head, 6);
        assert_eq!(cursors.spans()[2].head, 11);

        cursors.add(CursorSpan { anchor: 0, head: 7 });
        assert_eq!(cursors.spans().len(), 2);
    }
}
