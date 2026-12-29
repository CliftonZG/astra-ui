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
    /// Dispatches a logical key press with optional modifiers (`primary` = Cmd/Ctrl).
    KeyDown {
        key: String,
        #[serde(default)]
        primary: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        alt: bool,
    },
    /// Dispatches a pointer scroll/wheel delta `(dx, dy)` at logical coordinate `(x, y)`.
    Scroll {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    },
    /// Captures a screenshot of the current frame, optionally saving to `path` at `scale`.
    CaptureScreenshot {
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        scale: Option<f32>,
    },
    /// Returns a compact browser-use-style semantic snapshot with stable `[eN]` refs and actions.
    Snapshot {
        #[serde(default)]
        filter: Option<String>,
        #[serde(default)]
        interactive_only: bool,
    },
    /// Executes an action directly on a snapshot element ref (`"e1"`, `"e2"`, ...).
    Act {
        ref_id: String,
        action: String,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        dx: Option<f32>,
        #[serde(default)]
        dy: Option<f32>,
    },
    /// Runs automated layout, clipping, overlap, and accessibility checks without a screenshot.
    Audit,
    /// Evaluates a behavioral assertion against the live semantic tree.
    Expect {
        assertion: String,
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        count: Option<usize>,
    },
    /// Returns the recent action/event trace recorded by the host.
    Trace,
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
    Screenshot {
        width: u32,
        height: u32,
        pixel_hash: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    Snapshot {
        text: String,
        elements: Vec<crate::snapshot::SnapshotElement>,
    },
    ActionResult {
        message: String,
        snapshot: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff: Option<crate::snapshot::SnapshotDiff>,
    },
    ExpectResult {
        passed: bool,
        detail: String,
    },
    Trace {
        entries: Vec<crate::snapshot::TraceEntry>,
    },
    Audit {
        issues: Vec<crate::snapshot::AuditIssue>,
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

    #[test]
    fn key_scroll_and_screenshot_commands_roundtrip_json_with_defaults() {
        let key: AutomationCommand =
            serde_json::from_str(r#"{"cmd":"key_down","key":"Tab"}"#).expect("key_down");
        assert_eq!(
            key,
            AutomationCommand::KeyDown {
                key: "Tab".into(),
                primary: false,
                shift: false,
                alt: false,
            }
        );
        let scroll: AutomationCommand =
            serde_json::from_str(r#"{"cmd":"scroll","x":10.0,"y":20.0,"dx":0.0,"dy":40.0}"#)
                .expect("scroll");
        assert_eq!(
            scroll,
            AutomationCommand::Scroll {
                x: 10.0,
                y: 20.0,
                dx: 0.0,
                dy: 40.0,
            }
        );
        let shot: AutomationCommand =
            serde_json::from_str(r#"{"cmd":"capture_screenshot","path":"/tmp/out.png"}"#)
                .expect("capture_screenshot");
        assert_eq!(
            shot,
            AutomationCommand::CaptureScreenshot {
                path: Some("/tmp/out.png".into()),
                scale: None,
            }
        );
        let resp = AutomationResponse::Screenshot {
            width: 320,
            height: 200,
            pixel_hash: 0x1234,
            path: None,
        };
        let encoded = serde_json::to_string(&resp).expect("serialize");
        assert!(!encoded.contains("\"path\""), "skip None path: {encoded}");
        let decoded: AutomationResponse = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded, resp);
    }
}
