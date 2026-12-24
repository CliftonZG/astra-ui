//! Decoded per-frame materialization metadata carried on `LazyColumn` / `LazyRow` labels.

use crate::scroll::ScrollSpec;

/// Decoded per-frame materialization metadata carried on `LazyColumn` / `LazyRow` labels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LazyMeta {
    pub indices: Vec<usize>,
    pub pending_offset: Option<f32>,
}

impl LazyMeta {
    /// Encodes a [`ScrollSpec`] plus materialized item indices and an optional pending offset.
    #[must_use]
    pub fn encode(spec: &ScrollSpec, indices: &[usize], pending_offset: Option<f32>) -> String {
        let mut out = spec.encode();
        if indices.is_empty() && pending_offset.is_none() {
            return out;
        }
        out.push('|');
        for (pos, idx) in indices.iter().enumerate() {
            if pos > 0 {
                out.push(';');
            }
            out.push_str(&idx.to_string());
        }
        if let Some(offset) = pending_offset {
            out.push_str("|@");
            out.push_str(&format!("{offset:.2}"));
        }
        out
    }

    /// Parses materialized item indices and optional pending offset from a node label.
    #[must_use]
    pub fn decode(raw: &str) -> Self {
        let mut parts = raw.split('|');
        let _spec = parts.next();
        let mut indices = Vec::new();
        let mut pending_offset = None;
        for part in parts {
            if let Some(raw_offset) = part.strip_prefix('@') {
                pending_offset = raw_offset.parse::<f32>().ok().filter(|v| v.is_finite());
            } else if !part.is_empty() {
                indices = part
                    .split(';')
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<usize>().ok())
                    .collect();
            }
        }
        Self {
            indices,
            pending_offset,
        }
    }

    /// Removes any trailing `|@offset` suffix so retained nodes compare cleanly across frames.
    #[must_use]
    pub fn strip_pending_offset(raw: &str) -> (Option<f32>, String) {
        let Some((head, tail)) = raw.rsplit_once("|@") else {
            return (None, raw.to_owned());
        };
        let parsed = tail.parse::<f32>().ok().filter(|v| v.is_finite());
        (parsed, head.to_owned())
    }
}
