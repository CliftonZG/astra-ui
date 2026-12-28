//! Branching AI chat thread model, streaming telemetry, multimodal composer state,
//! and Open/Closed [`MessagePartRegistry`] for Gemini / ChatGPT / Claude / Grok /
//! DeepSeek / Hermes-style conversational apps.

use astra_style_layout::ThemeTokens;
use astra_widgets::ViewNode;
use std::collections::BTreeMap;

/// Stable identifier for a message node inside a [`ConversationTree`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MessageId(pub u64);

/// Author role of a message in an AI conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
    Tool,
}

/// Live streaming status of an assistant response.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StreamPhase {
    Idle,
    Connecting,
    Thinking,
    Streaming { tokens_per_sec: f32, ttft_ms: u32 },
    Complete { total_tokens: u32, elapsed_ms: u32 },
    Stopped,
    Error,
}

/// Reasoning / effort selector shared across Gemini, ChatGPT, Claude, Grok, DeepSeek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThinkingEffort {
    Fast,
    #[default]
    Balanced,
    DeepThink,
    Research,
}

/// Selectable AI model descriptor shown in the model switcher pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub supports_thinking: bool,
    pub supports_vision: bool,
    pub supports_tools: bool,
    pub context_window_k: u32,
}

/// Attachment chip inside the multimodal composer tray.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComposerAttachment {
    Image { name: String, width: u32, height: u32 },
    File { name: String, mime: String, size_kb: u32 },
    PastedSnippet { label: String, line_count: usize },
    Connector { name: String },
}

/// User feedback / action state attached to an assistant message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MessageFeedback {
    pub thumb: Option<bool>,
    pub copied: bool,
    pub speaking_tts: bool,
}

/// Structured content part inside a message (extensible via `Custom`).
#[derive(Debug, Clone, PartialEq)]
pub enum MessagePart {
    Text(String),
    Code { language: String, code: String },
    ArtifactRef { artifact_id: String, title: String, version: u32 },
    CitationRef { index: usize },
    Custom { kind: String, payload: String },
}

/// Open/Closed renderer trait for custom rich assistant cards (weather, charts, widgets).
pub trait MessagePartRenderer: Send + Sync {
    fn part_kind(&self) -> &str;
    fn render(&self, payload: &str, theme: &ThemeTokens) -> ViewNode;
}

/// Open/Closed registry of custom [`MessagePartRenderer`]s.
#[derive(Default)]
pub struct MessagePartRegistry {
    renderers: BTreeMap<String, Box<dyn MessagePartRenderer>>,
}

impl MessagePartRegistry {
    pub fn register<R: MessagePartRenderer + 'static>(&mut self, renderer: R) {
        self.renderers
            .insert(renderer.part_kind().to_string(), Box::new(renderer));
    }

    #[must_use]
    pub fn render_custom(&self, kind: &str, payload: &str, theme: &ThemeTokens) -> Option<ViewNode> {
        self.renderers.get(kind).map(|r| r.render(payload, theme))
    }
}

/// Single node in a branching [`ConversationTree`].
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub id: MessageId,
    pub parent: Option<MessageId>,
    pub children: Vec<MessageId>,
    pub active_child: usize,
    pub role: MessageRole,
    pub model_label: Option<String>,
    pub parts: Vec<MessagePart>,
    pub stream: StreamPhase,
    pub feedback: MessageFeedback,
}

impl ChatMessage {
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for p in &self.parts {
            if let MessagePart::Text(t) = p {
                out.push_str(t);
            }
        }
        out
    }
}

/// Branching conversation tree supporting ChatGPT/Claude/Gemini regenerate & edit branches.
#[derive(Debug, Clone)]
pub struct ConversationTree {
    pub title: String,
    pub pinned: bool,
    pub project_folder: Option<String>,
    pub roots: Vec<MessageId>,
    pub active_root: usize,
    nodes: BTreeMap<MessageId, ChatMessage>,
    next_id: u64,
}

impl Default for ConversationTree {
    fn default() -> Self {
        Self::new("New Chat")
    }
}

impl ConversationTree {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            pinned: false,
            project_folder: None,
            roots: Vec::new(),
            active_root: 0,
            nodes: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Appends a message under `parent` (or as a root) and makes it the active branch.
    pub fn append(
        &mut self,
        parent: Option<MessageId>,
        role: MessageRole,
        model_label: Option<String>,
        parts: Vec<MessagePart>,
        stream: StreamPhase,
    ) -> MessageId {
        let id = MessageId(self.next_id);
        self.next_id += 1;
        self.nodes.insert(
            id,
            ChatMessage {
                id,
                parent,
                children: Vec::new(),
                active_child: 0,
                role,
                model_label,
                parts,
                stream,
                feedback: MessageFeedback::default(),
            },
        );
        match parent {
            Some(pid) => {
                if let Some(p) = self.nodes.get_mut(&pid) {
                    p.children.push(id);
                    p.active_child = p.children.len() - 1;
                }
            }
            None => {
                self.roots.push(id);
                self.active_root = self.roots.len() - 1;
            }
        }
        id
    }

    /// Creates a new sibling branch for `target_id` (used for Regenerate or Edit-User-Message).
    pub fn create_sibling_branch(
        &mut self,
        target_id: MessageId,
        parts: Vec<MessagePart>,
        stream: StreamPhase,
    ) -> Option<MessageId> {
        let (parent, role, model_label) = {
            let m = self.nodes.get(&target_id)?;
            (m.parent, m.role, m.model_label.clone())
        };
        Some(self.append(parent, role, model_label, parts, stream))
    }

    /// Appends a streaming token chunk to the trailing text part of `id`.
    pub fn push_stream_delta(&mut self, id: MessageId, delta: &str, tps: f32, ttft_ms: u32) -> bool {
        let Some(msg) = self.nodes.get_mut(&id) else {
            return false;
        };
        msg.stream = StreamPhase::Streaming { tokens_per_sec: tps, ttft_ms };
        if let Some(MessagePart::Text(last)) = msg.parts.last_mut() {
            last.push_str(delta);
        } else {
            msg.parts.push(MessagePart::Text(delta.to_string()));
        }
        true
    }

    /// Switches between sibling versions (`delta = -1` for `<`, `+1` for `>`).
    pub fn switch_sibling(&mut self, id: MessageId, delta: isize) -> Option<MessageId> {
        let parent = self.nodes.get(&id)?.parent;
        match parent {
            Some(pid) => {
                let p = self.nodes.get_mut(&pid)?;
                if p.children.is_empty() {
                    return None;
                }
                let next = (p.active_child as isize + delta)
                    .clamp(0, p.children.len() as isize - 1) as usize;
                p.active_child = next;
                Some(p.children[next])
            }
            None => {
                if self.roots.is_empty() {
                    return None;
                }
                let next = (self.active_root as isize + delta)
                    .clamp(0, self.roots.len() as isize - 1) as usize;
                self.active_root = next;
                Some(self.roots[next])
            }
        }
    }

    /// Returns `(1-based index, total siblings)` for `< 2 / 3 >` version switcher chrome.
    #[must_use]
    pub fn sibling_position(&self, id: MessageId) -> (usize, usize) {
        let Some(msg) = self.nodes.get(&id) else {
            return (1, 1);
        };
        let list = match msg.parent {
            Some(pid) => self.nodes.get(&pid).map(|p| &p.children[..]).unwrap_or(&[]),
            None => &self.roots[..],
        };
        let pos = list.iter().position(|&x| x == id).unwrap_or(0);
        (pos + 1, list.len().max(1))
    }

    /// Walks the currently active branch from root to leaf.
    #[must_use]
    pub fn active_path(&self) -> Vec<&ChatMessage> {
        let mut path = Vec::new();
        let Some(&first) = self.roots.get(self.active_root) else {
            return path;
        };
        let mut curr = Some(first);
        while let Some(id) = curr {
            let Some(node) = self.nodes.get(&id) else {
                break;
            };
            path.push(node);
            curr = node.children.get(node.active_child).copied();
        }
        path
    }

    #[must_use]
    pub fn get(&self, id: MessageId) -> Option<&ChatMessage> {
        self.nodes.get(&id)
    }

    pub fn get_mut(&mut self, id: MessageId) -> Option<&mut ChatMessage> {
        self.nodes.get_mut(&id)
    }
}

/// Multimodal prompt composer state (Gemini / ChatGPT / Claude / Grok / DeepSeek).
#[derive(Debug, Clone)]
pub struct ComposerState {
    pub draft_text: String,
    pub selected_model: ModelSpec,
    pub effort: ThinkingEffort,
    pub web_search_enabled: bool,
    pub deep_research_enabled: bool,
    pub canvas_mode_enabled: bool,
    pub voice_available: bool,
    pub attachments: Vec<ComposerAttachment>,
    pub estimated_tokens: u32,
}

impl Default for ComposerState {
    fn default() -> Self {
        Self {
            draft_text: String::new(),
            selected_model: ModelSpec {
                id: "gemini-2.5-pro".into(),
                display_name: "Gemini Pro".into(),
                provider: "Google".into(),
                supports_thinking: true,
                supports_vision: true,
                supports_tools: true,
                context_window_k: 1_000,
            },
            effort: ThinkingEffort::Balanced,
            web_search_enabled: true,
            deep_research_enabled: false,
            canvas_mode_enabled: false,
            voice_available: true,
            attachments: Vec::new(),
            estimated_tokens: 0,
        }
    }
}

impl ComposerState {
    pub fn set_draft(&mut self, text: impl Into<String>) {
        self.draft_text = text.into();
        self.estimated_tokens = ((self.draft_text.len() as f32) / 4.0).ceil() as u32
            + (self.attachments.len() as u32) * 256;
    }

    #[must_use]
    pub fn can_send(&self) -> bool {
        !self.draft_text.trim().is_empty() || !self.attachments.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_tree_branches_streams_and_switches_siblings() {
        let mut tree = ConversationTree::new("Architecture Chat");
        let u1 = tree.append(
            None,
            MessageRole::User,
            None,
            vec![MessagePart::Text("Explain CRDTs".into())],
            StreamPhase::Complete { total_tokens: 4, elapsed_ms: 0 },
        );
        let a1 = tree.append(
            Some(u1),
            MessageRole::Assistant,
            Some("Claude".into()),
            vec![MessagePart::Text("Version 1".into())],
            StreamPhase::Complete { total_tokens: 20, elapsed_ms: 400 },
        );
        let a2 = tree
            .create_sibling_branch(a1, vec![MessagePart::Text("Version 2".into())], StreamPhase::Connecting)
            .unwrap();
        assert!(tree.push_stream_delta(a2, " streamed", 84.0, 210));
        assert_eq!(tree.sibling_position(a2), (2, 2));
        assert_eq!(tree.active_path().last().unwrap().plain_text(), "Version 2 streamed");

        assert_eq!(tree.switch_sibling(a2, -1), Some(a1));
        assert_eq!(tree.active_path().last().unwrap().plain_text(), "Version 1");
    }
}
