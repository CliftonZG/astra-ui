//! Chunked line-indexed rope/sum-tree buffer for large multi-million-line documents and logs.
//!
//! Stores text as bounded chunks with precomputed byte and newline summaries so line counts,
//! line indexing, and localized edits avoid shifting an entire flat `String`.

const CHUNK_TARGET_BYTES: usize = 4096;

#[derive(Debug, Clone)]
struct Chunk {
    text: String,
    newlines: usize,
}

impl Chunk {
    fn from_text(text: String) -> Self {
        let newlines = text.bytes().filter(|&b| b == b'\n').count();
        Self { text, newlines }
    }
}

/// Chunked rope buffer with cached byte length and newline counts.
#[derive(Debug, Clone, Default)]
pub struct RopeBuffer {
    chunks: Vec<Chunk>,
    total_bytes: usize,
    total_newlines: usize,
}

impl RopeBuffer {
    /// Creates an empty rope buffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a rope buffer split into bounded chunks from `text`.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut rope = Self::new();
        if text.is_empty() {
            return rope;
        }
        let mut start = 0usize;
        while start < text.len() {
            let mut end = (start + CHUNK_TARGET_BYTES).min(text.len());
            while end < text.len() && !text.is_char_boundary(end) {
                end += 1;
            }
            let chunk = Chunk::from_text(text[start..end].to_string());
            rope.total_bytes += chunk.text.len();
            rope.total_newlines += chunk.newlines;
            rope.chunks.push(chunk);
            start = end;
        }
        rope
    }

    /// Returns total UTF-8 byte length.
    #[must_use]
    pub const fn len_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns `true` if empty.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.total_bytes == 0
    }

    /// Returns total 1-based line count (`newlines + 1`).
    #[must_use]
    pub const fn line_count(&self) -> usize {
        self.total_newlines + 1
    }

    /// Appends `text` to the end of the rope buffer.
    pub fn push_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let added_nl = text.bytes().filter(|&b| b == b'\n').count();
        self.total_bytes += text.len();
        self.total_newlines += added_nl;
        if let Some(last) = self.chunks.last_mut() {
            if last.text.len() + text.len() <= CHUNK_TARGET_BYTES {
                last.text.push_str(text);
                last.newlines += added_nl;
                return;
            }
        }
        let mut start = 0usize;
        while start < text.len() {
            let mut end = (start + CHUNK_TARGET_BYTES).min(text.len());
            while end < text.len() && !text.is_char_boundary(end) {
                end += 1;
            }
            self.chunks
                .push(Chunk::from_text(text[start..end].to_string()));
            start = end;
        }
    }

    /// Inserts `insert` at UTF-8 byte offset `byte_pos`.
    pub fn insert(&mut self, byte_pos: usize, insert: &str) {
        if insert.is_empty() {
            return;
        }
        if byte_pos >= self.total_bytes {
            self.push_str(insert);
            return;
        }
        let (ci, local) = self.locate(byte_pos);
        let chunk = &mut self.chunks[ci];
        let safe_local = floor_char_boundary(&chunk.text, local);
        chunk.text.insert_str(safe_local, insert);
        let added_nl = insert.bytes().filter(|&b| b == b'\n').count();
        chunk.newlines += added_nl;
        self.total_bytes += insert.len();
        self.total_newlines += added_nl;

        if chunk.text.len() > CHUNK_TARGET_BYTES * 2 {
            let split_at = floor_char_boundary(&chunk.text, chunk.text.len() / 2);
            let right_text = chunk.text.split_off(split_at);
            chunk.newlines = chunk.text.bytes().filter(|&b| b == b'\n').count();
            self.chunks.insert(ci + 1, Chunk::from_text(right_text));
        }
    }

    /// Returns the text of 0-based `line_idx` (excluding trailing `\n`), if in range.
    #[must_use]
    pub fn line(&self, line_idx: usize) -> Option<String> {
        if line_idx >= self.line_count() {
            return None;
        }
        let mut cur_line = 0usize;
        let mut out = String::new();
        let mut collecting = line_idx == 0;
        for chunk in &self.chunks {
            if !collecting && cur_line + chunk.newlines < line_idx {
                cur_line += chunk.newlines;
                continue;
            }
            for ch in chunk.text.chars() {
                if ch == '\n' {
                    if collecting {
                        return Some(out);
                    }
                    cur_line += 1;
                    if cur_line == line_idx {
                        collecting = true;
                    }
                } else if collecting {
                    out.push(ch);
                }
            }
        }
        collecting.then_some(out)
    }

    fn locate(&self, byte_pos: usize) -> (usize, usize) {
        let mut offset = 0usize;
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if byte_pos < offset + chunk.text.len() {
                return (idx, byte_pos - offset);
            }
            offset += chunk.text.len();
        }
        let last = self.chunks.len().saturating_sub(1);
        (last, self.chunks.get(last).map_or(0, |c| c.text.len()))
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rope_handles_100k_lines_insert_and_line_lookup() {
        let mut rope = RopeBuffer::new();
        for i in 0..100_000 {
            rope.push_str(&format!("line {i}\n"));
        }
        assert_eq!(rope.line_count(), 100_001);
        assert_eq!(rope.line(0).as_deref(), Some("line 0"));
        assert_eq!(rope.line(99_999).as_deref(), Some("line 99999"));
        assert_eq!(rope.line(100_001), None);

        rope.insert(0, "HEADER\n");
        assert_eq!(rope.line_count(), 100_002);
        assert_eq!(rope.line(0).as_deref(), Some("HEADER"));
        assert_eq!(rope.line(1).as_deref(), Some("line 0"));
    }
}
