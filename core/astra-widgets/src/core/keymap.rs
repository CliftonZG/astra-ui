//! Context-sensitive multi-chord keymap dispatcher, inspired by GPUI's `keymap`.
//!
//! Supports both single-stroke bindings (`"cmd-s"`) and multi-stroke chords (`"cmd-k cmd-s"`),
//! optionally scoped to a focus context (`"Editor"`, `"Terminal"`, etc.).

use std::any::{Any, TypeId};
use std::collections::HashMap;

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

/// Human-readable binding summary returned by [`Keymap`] introspection methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBindingInfo {
    /// Space-separated normalized chord (e.g. `"cmd-k cmd-s"`).
    pub chord: String,
    /// Action identifier triggered when the chord matches.
    pub action: String,
    /// Optional focus context scope (e.g. `"Editor"`), or `None` for global bindings.
    pub context: Option<String>,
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
    pub fn bind(&mut self, chord: &str, action: impl Into<String>, context: Option<&str>) {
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

    /// Returns the currently buffered strokes of an in-progress multi-stroke chord
    /// (empty when idle). Ideal for rendering a live status-bar or Which-Key HUD (`⌘K …`).
    #[must_use]
    pub fn pending_chord(&self) -> &[String] {
        &self.pending
    }

    /// Returns `true` when one or more prefix strokes are buffered awaiting completion.
    #[must_use]
    pub fn is_chord_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Returns every binding targeting `action` (for Command Palette badges, tooltips, and `C-h k`).
    #[must_use]
    pub fn bindings_for_action(&self, action: &str) -> Vec<KeyBindingInfo> {
        self.bindings
            .iter()
            .filter(|b| b.action == action)
            .map(Self::binding_info)
            .collect()
    }

    /// Returns every binding whose chord starts with `prefix` and applies in `active_context`
    /// (for live Which-Key chord continuation popups).
    #[must_use]
    pub fn bindings_for_prefix(
        &self,
        prefix: &[String],
        active_context: Option<&str>,
    ) -> Vec<KeyBindingInfo> {
        self.bindings
            .iter()
            .filter(|b| {
                b.context
                    .as_deref()
                    .is_none_or(|req| active_context == Some(req))
                    && b.chord.len() > prefix.len()
                    && b.chord[..prefix.len()] == *prefix
            })
            .map(Self::binding_info)
            .collect()
    }

    /// Returns all registered bindings in declaration order.
    #[must_use]
    pub fn all_bindings(&self) -> Vec<KeyBindingInfo> {
        self.bindings.iter().map(Self::binding_info).collect()
    }

    fn binding_info(b: &KeyBinding) -> KeyBindingInfo {
        KeyBindingInfo {
            chord: b.chord.join(" "),
            action: b.action.clone(),
            context: b.context.clone(),
        }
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
    /// Feeds one normalized keystroke against a root-to-leaf `focus_contexts` path.
    ///
    /// Deepest context takes precedence over ancestors; falls back to global bindings.
    pub fn dispatch_path(&mut self, stroke: &str, focus_contexts: &[&str]) -> KeyMatch<'_> {
        let normalized = stroke.trim().to_ascii_lowercase();
        self.pending.push(normalized);

        let mut matched: Option<(usize, usize)> = None; // (specificity_depth, binding_idx)
        let mut is_prefix = false;

        for (idx, b) in self.bindings.iter().enumerate() {
            let depth = match b.context.as_deref() {
                None => 0,
                Some(req) => match focus_contexts.iter().rposition(|&c| c == req) {
                    Some(pos) => pos + 1,
                    None => continue,
                },
            };
            if b.chord == self.pending {
                if matched.is_none_or(|(best_d, _)| depth >= best_d) {
                    matched = Some((depth, idx));
                }
            } else if b.chord.len() > self.pending.len()
                && b.chord[..self.pending.len()] == self.pending[..]
            {
                is_prefix = true;
            }
        }

        if let Some((_, idx)) = matched {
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

/// Type-erased UI action that bubbles up a focus path (inspired by GPUI `action.rs`).
pub trait Action: Any + Send + Sync {
    /// Human-readable action name for logging/keymaps.
    fn name(&self) -> &'static str;
    /// Downcast handle.
    fn as_any(&self) -> &dyn Any;
}

type ErasedHandler = Box<dyn FnMut(&dyn Action) -> bool + Send>;

/// Per-node action listener map used during focus-path bubbling.
#[derive(Default)]
struct ActionNode {
    handlers: HashMap<TypeId, ErasedHandler>,
}

/// Focus-path typed action dispatcher bubbling from deepest focused node to root.
#[derive(Default)]
pub struct ActionDispatcher {
    nodes: HashMap<u64, ActionNode>,
}

impl ActionDispatcher {
    /// Creates an empty dispatcher.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a typed handler for `A` on focus node `node_id`.
    ///
    /// Return `true` to consume the action and stop bubbling, or `false` to let it continue upward.
    pub fn on_action<A: Action>(
        &mut self,
        node_id: u64,
        mut handler: impl FnMut(&A) -> bool + Send + 'static,
    ) {
        let entry = self.nodes.entry(node_id).or_default();
        entry.handlers.insert(
            TypeId::of::<A>(),
            Box::new(move |act| act.as_any().downcast_ref::<A>().is_some_and(&mut handler)),
        );
    }

    /// Bubbles `action` from the end of `focus_path` (deepest focused node) back to the root.
    ///
    /// Returns `true` if any ancestor consumed the action.
    pub fn bubble<A: Action>(&mut self, focus_path: &[u64], action: &A) -> bool {
        let tid = TypeId::of::<A>();
        for &node_id in focus_path.iter().rev() {
            if let Some(node) = self.nodes.get_mut(&node_id) {
                if let Some(handler) = node.handlers.get_mut(&tid) {
                    if handler(action) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct SaveAction {
        format: bool,
    }
    impl Action for SaveAction {
        fn name(&self) -> &'static str {
            "save"
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[test]
    fn keymap_handles_multi_stroke_chords_and_context_overrides() {
        let mut km = Keymap::new();
        km.bind("cmd-k cmd-s", "open_shortcuts", None);
        km.bind("cmd-s", "save_file", None);
        km.bind("cmd-s", "editor_save_format", Some("Editor"));

        assert_eq!(km.dispatch("cmd-k", None), KeyMatch::Pending);
        assert_eq!(km.pending_chord(), &["cmd-k"]);
        assert!(km.is_chord_pending());
        let continuations = km.bindings_for_prefix(km.pending_chord(), None);
        assert_eq!(continuations.len(), 1);
        assert_eq!(continuations[0].action, "open_shortcuts");
        assert_eq!(
            km.dispatch("cmd-s", None),
            KeyMatch::Matched("open_shortcuts")
        );
        assert!(km.pending_chord().is_empty());

        let save_bindings = km.bindings_for_action("save_file");
        assert_eq!(save_bindings.len(), 1);
        assert_eq!(save_bindings[0].chord, "cmd-s");
        assert!(km.all_bindings().len() >= 3);

        assert_eq!(km.dispatch("cmd-s", None), KeyMatch::Matched("save_file"));
        assert_eq!(
            km.dispatch("cmd-s", Some("Editor")),
            KeyMatch::Matched("editor_save_format")
        );

        assert_eq!(km.dispatch("cmd-k", None), KeyMatch::Pending);
        assert_eq!(km.dispatch("escape", None), KeyMatch::NoMatch);
        // Pending chord cleared after mismatch.
        assert_eq!(km.dispatch("cmd-s", None), KeyMatch::Matched("save_file"));

        // Deepest context wins on path dispatch.
        km.bind("cmd-s", "terminal_save", Some("Terminal"));
        assert_eq!(
            km.dispatch_path("cmd-s", &["Workspace", "Editor", "Terminal"]),
            KeyMatch::Matched("terminal_save")
        );
    }

    #[test]
    fn action_dispatcher_bubbles_from_leaf_to_root_until_consumed() {
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let mut disp = ActionDispatcher::new();

        let l_root = std::sync::Arc::clone(&log);
        disp.on_action::<SaveAction>(1, move |a| {
            l_root
                .lock()
                .expect("lock")
                .push(format!("root:{}", a.format));
            true
        });
        let l_mid = std::sync::Arc::clone(&log);
        disp.on_action::<SaveAction>(2, move |a| {
            l_mid
                .lock()
                .expect("lock")
                .push(format!("mid:{}", a.format));
            false // pass upward
        });
        let l_leaf = std::sync::Arc::clone(&log);
        disp.on_action::<SaveAction>(3, move |_| {
            l_leaf.lock().expect("lock").push("leaf".into());
            true
        });

        // Consumed at leaf (3) -> mid and root not called.
        assert!(disp.bubble(&[1, 2, 3], &SaveAction { format: true }));
        // Bubble from mid (2) -> passes through mid, consumed at root (1).
        assert!(disp.bubble(&[1, 2], &SaveAction { format: false }));
        assert_eq!(
            *log.lock().expect("lock"),
            vec!["leaf", "mid:false", "root:false"]
        );
    }
}
