//! Context-sensitive multi-chord keymap dispatcher, inspired by GPUI's `keymap`.
//!
//! Supports both single-stroke bindings (`"cmd-s"`) and multi-stroke chords (`"cmd-k cmd-s"`),
//! optionally scoped to a focus context (`"Editor"`, `"Terminal"`, etc.).

/// Outcome of feeding a single keystroke into [`Keymap::dispatch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyMatch<'a> {
    /// Complete chord matched this action ID.
    Matched(&'a str),
    /// Prefix of one or more multi-stroke chords — wait for the next keystroke.
    Pending,
    /// No binding matched; pending chord state has been cleared.
    NoMatch,
}

#[derive(Debug, Clone)]
struct KeyBinding {
    chord: Vec<String>,
    action: String,
    context: Option<String>,
}

/// Ordered keymap supporting optional focus contexts and multi-stroke chords.
#[derive(Debug, Default)]
pub struct Keymap {
    bindings: Vec<KeyBinding>,
    pending: Vec<String>,
}

impl Keymap {
    /// Creates an empty keymap.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Binds a space-separated chord (e.g. `"cmd-k cmd-s"`) to `action`, optionally scoped to `context`.
    pub fn bind(
        &mut self,
        chord: &str,
        action: impl Into<String>,
        context: Option<&str>,
    ) {
        let strokes: Vec<String> = chord
            .split_whitespace()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if strokes.is_empty() {
            return;
        }
        self.bindings.push(KeyBinding {
            chord: strokes,
            action: action.into(),
            context: context.map(str::to_string),
        });
    }

    /// Clears any in-progress multi-stroke chord.
    pub fn reset_pending(&mut self) {
        self.pending.clear();
    }

    /// Feeds one normalized keystroke (e.g. `"cmd-k"`) given the active focus context chain.
    ///
    /// Later matching bindings override earlier ones (matching VS Code / Zed precedence).
    pub fn dispatch(&mut self, stroke: &str, active_context: Option<&str>) -> KeyMatch<'_> {
        let normalized = stroke.trim().to_ascii_lowercase();
        self.pending.push(normalized);

        let mut matched_idx: Option<usize> = None;
        let mut is_prefix = false;

        for (idx, b) in self.bindings.iter().enumerate() {
            if let Some(ref required) = b.context {
                if active_context != Some(required.as_str()) {
                    continue;
                }
            }
            if b.chord == self.pending {
                matched_idx = Some(idx);
            } else if b.chord.len() > self.pending.len()
                && b.chord[..self.pending.len()] == self.pending[..]
            {
                is_prefix = true;
            }
        }

        if let Some(idx) = matched_idx {
            self.pending.clear();
            KeyMatch::Matched(&self.bindings[idx].action)
        } else if is_prefix {
            KeyMatch::Pending
        } else {
            self.pending.clear();
            KeyMatch::NoMatch
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keymap_handles_multi_stroke_chords_and_context_overrides() {
        let mut km = Keymap::new();
        km.bind("cmd-k cmd-s", "open_shortcuts", None);
        km.bind("cmd-s", "save_file", None);
        km.bind("cmd-s", "editor_save_format", Some("Editor"));

        assert_eq!(km.dispatch("cmd-k", None), KeyMatch::Pending);
        assert_eq!(km.dispatch("cmd-s", None), KeyMatch::Matched("open_shortcuts"));

        assert_eq!(km.dispatch("cmd-s", None), KeyMatch::Matched("save_file"));
        assert_eq!(
            km.dispatch("cmd-s", Some("Editor")),
            KeyMatch::Matched("editor_save_format")
        );

        assert_eq!(km.dispatch("cmd-k", None), KeyMatch::Pending);
        assert_eq!(km.dispatch("escape", None), KeyMatch::NoMatch);
        // Pending chord cleared after mismatch.
        assert_eq!(km.dispatch("cmd-s", None), KeyMatch::Matched("save_file"));
    }
}
