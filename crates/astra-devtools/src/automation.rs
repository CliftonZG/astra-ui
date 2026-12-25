//! JSON-serializable MCP automation protocol model inspired by Floem's `crates/mcp` & `automation.rs`.
//!
//! Decoupled from stdio/TCP transport so any agent or test runner can inspect nodes,
//! trigger clicks/input, resize windows, and read frame timing metrics cleanly.

use serde::{Deserialize, Serialize};

/// Automation command sent by an MCP client or headless test controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum AutomationCommand {
    /// Lists all visible semantic nodes (optionally filtered by substring).
    QueryNodes { filter: Option<String> },
    /// Clicks the center of the first node whose label matches `label`.
    ClickLabel { label: String },
    /// Dispatches text input into the currently focused node.
    InputText { text: String },
    /// Resizes the logical viewport dimensions.
    Resize { width: f32, height: f32 },
    /// Requests current frame-timing and node-count diagnostics.
    GetMetrics,
}

/// Compact semantic node entry returned in [`AutomationResponse::Nodes`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationNode {
    pub id: u64,
    pub role: String,
    pub label: String,
    pub bounds: [f32; 4],
    pub focused: bool,
}

/// Structured response returned by an app host implementing [`AutomationHandler`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum AutomationResponse {
    Ok {
        message: String,
    },
    Nodes {
        nodes: Vec<AutomationNode>,
    },
    Metrics {
        node_count: usize,
        frame_ms: f64,
        hit_target_count: usize,
    },
    NotFound {
        query: String,
    },
    Error {
        message: String,
    },
}

/// Trait implemented by any host (GUI window or headless `TestScene`) accepting automation commands.
pub trait AutomationHandler {
    fn handle_command(&mut self, cmd: AutomationCommand) -> AutomationResponse;
}

/// Parses a JSON command string, executes it against `handler`, and returns JSON.
pub fn dispatch_automation_json(handler: &mut impl AutomationHandler, raw_json: &str) -> String {
    let resp = match serde_json::from_str::<AutomationCommand>(raw_json) {
        Ok(cmd) => handler.handle_command(cmd),
        Err(err) => AutomationResponse::Error {
            message: format!("invalid automation command: {err}"),
        },
    };
    serde_json::to_string(&resp)
        .unwrap_or_else(|e| format!(r#"{{"status":"error","message":"serialize failed: {e}"}}"#))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockHost;
    impl AutomationHandler for MockHost {
        fn handle_command(&mut self, cmd: AutomationCommand) -> AutomationResponse {
            match cmd {
                AutomationCommand::ClickLabel { label } => AutomationResponse::Ok {
                    message: format!("clicked {label}"),
                },
                AutomationCommand::GetMetrics => AutomationResponse::Metrics {
                    node_count: 12,
                    frame_ms: 0.42,
                    hit_target_count: 4,
                },
                _ => AutomationResponse::NotFound {
                    query: "other".into(),
                },
            }
        }
    }

    #[test]
    fn automation_json_roundtrips_commands_and_errors() {
        let mut host = MockHost;
        let out = dispatch_automation_json(&mut host, r#"{"cmd":"click_label","label":"Save"}"#);
        let parsed: AutomationResponse = serde_json::from_str(&out).expect("parse response");
        assert_eq!(
            parsed,
            AutomationResponse::Ok {
                message: "clicked Save".into()
            }
        );

        let err = dispatch_automation_json(&mut host, r#"{"cmd":"bogus"}"#);
        assert!(err.contains(r#""status":"error""#));
    }
}
