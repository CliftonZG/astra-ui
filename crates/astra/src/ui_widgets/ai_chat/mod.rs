//! AI Assistant & Agentic Chat GUI suite for Gemini, ChatGPT, Claude, Grok,
//! DeepSeek, and Hermes-class applications.
//!
//! - [`thread`] & [`chat_view`]: Branching conversation tree (`< 2/3 >`), live streaming
//!   telemetry, sidebar (Projects/Gems/Folders), multimodal composer, OCP `MessagePartRegistry`.
//! - [`reasoning`]: Collapsible Thinking accordion, inline citation pills, Sources rail,
//!   and Deep Research multi-step progress tracker.
//! - [`agent_tools`]: Tool-call timeline cards, parallel subagent swimlanes, human-in-the-loop
//!   confirmation/approval cards, inline code diffs, and terminal output cards.
//! - [`artifacts`]: Split-screen Artifacts / Canvas side panel with version history,
//!   Preview/Code/Diff tabs, and inline Canvas comments.
//! - [`voice_live`]: Audio-reactive concentric Voice Live orb on `DrawCtx` + Live HUD.

pub mod agent_tools;
pub mod artifacts;
pub mod chat_view;
pub mod reasoning;
pub mod thread;
pub mod voice_live;

pub use agent_tools::{
    approval_card_view, inline_diff_card_view, subagent_lanes_view, terminal_output_card_view,
    tool_call_card_view, ApprovalDecision, ApprovalRequest, DiffLine, DiffLineKind,
    InlineDiffCard, RiskLevel, SubagentLane, TerminalOutputCard, ToolCallCard, ToolCallStatus,
};
pub use artifacts::{
    artifact_panel_view, chat_with_artifact_shell, ArtifactDoc, ArtifactKind, ArtifactTab,
    ArtifactVersion, CanvasComment,
};
pub use chat_view::{chat_composer_view, chat_sidebar_view, chat_thread_view, SidebarChatEntry};
pub use reasoning::{
    citation_pill_view, deep_research_card_view, reasoning_accordion_view, sources_rail_view,
    CitationSource, DeepResearchProgress, ReasoningTrace, ResearchStep, ResearchStepStatus,
    ThinkingStep,
};
pub use thread::{
    ChatMessage, ComposerAttachment, ComposerState, ConversationTree, MessageFeedback, MessageId,
    MessagePart, MessagePartRegistry, MessagePartRenderer, MessageRole, ModelSpec, StreamPhase,
    ThinkingEffort,
};
pub use voice_live::{paint_voice_orb, voice_live_hud_view, VoiceLiveState, VoicePhase};
