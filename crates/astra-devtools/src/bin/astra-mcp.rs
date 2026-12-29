//! Stdio MCP (Model Context Protocol) bridge for any running Astra UI app.
//!
//! Run an Astra app with `ASTRA_DEVTOOLS_PORT=7878 cargo run -p astra-app --example demo_gallery`
//! and point your MCP client at `astra-mcp` (reads `ASTRA_DEVTOOLS_PORT`, defaulting to `7878`).
//!
//! Exposes browser-use-style semantic tools (`astra_snapshot`, `astra_act`, `astra_audit`) so AI
//! agents inspect element trees, states, bounds, and valid actions directly without spamming
//! screenshots.

use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;

fn send_to_app(port: u16, cmd: &Value) -> Result<Value, String> {
    let addr = format!("127.0.0.1:{port}");
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| format!("failed to connect to Astra app at {addr}: {e}"))?;
    let mut line = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    stream.flush().map_err(|e| format!("flush error: {e}"))?;
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader
        .read_line(&mut resp)
        .map_err(|e| format!("read error: {e}"))?;
    serde_json::from_str(&resp).map_err(|e| format!("invalid JSON from app: {e} ({resp})"))
}

fn tool_list() -> Value {
    json!({
        "tools": [
            {
                "name": "astra_snapshot",
                "description": "Return a compact browser-use-style semantic element tree with stable [eN] refs, bounds, states, and valid actions.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "filter": { "type": "string" },
                        "interactive_only": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "astra_act",
                "description": "Act on a snapshot element ref (click, double_click, right_click, drag, hover, toggle, focus, type, scroll) and return a behavioral diff + updated snapshot.",
                "inputSchema": {
                    "type": "object",
                    "required": ["ref_id", "action"],
                    "properties": {
                        "ref_id": { "type": "string" },
                        "action": { "type": "string", "enum": ["click", "double_click", "right_click", "drag", "hover", "toggle", "focus", "type", "scroll"] },
                        "text": { "type": "string" },
                        "dx": { "type": "number" },
                        "dy": { "type": "number" }
                    }
                }
            },
            {
                "name": "astra_expect",
                "description": "Assert UI state/behavior (exists, not_exists, focused, selected, checked, disabled, enabled, min_count, max_count).",
                "inputSchema": {
                    "type": "object",
                    "required": ["assertion"],
                    "properties": {
                        "assertion": { "type": "string" },
                        "query": { "type": "string" },
                        "count": { "type": "integer" }
                    }
                }
            },
            {
                "name": "astra_trace",
                "description": "Return the recent action/event trace (action, target ref, fired callback ID, semantic change count).",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "astra_audit",
                "description": "Run structural layout, clipping, overlap, and accessibility checks without taking a screenshot.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "astra_click_label",
                "description": "Click the first element whose label contains the given text.",
                "inputSchema": {
                    "type": "object",
                    "required": ["label"],
                    "properties": { "label": { "type": "string" } }
                }
            },
            {
                "name": "astra_key_down",
                "description": "Dispatch a logical key press with optional modifiers.",
                "inputSchema": {
                    "type": "object",
                    "required": ["key"],
                    "properties": {
                        "key": { "type": "string" },
                        "primary": { "type": "boolean" },
                        "shift": { "type": "boolean" },
                        "alt": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "astra_resize",
                "description": "Resize the logical viewport dimensions.",
                "inputSchema": {
                    "type": "object",
                    "required": ["width", "height"],
                    "properties": {
                        "width": { "type": "number" },
                        "height": { "type": "number" }
                    }
                }
            },
            {
                "name": "astra_metrics",
                "description": "Return semantic node count, hit target count, and last frame paint stats.",
                "inputSchema": { "type": "object", "properties": {} }
            }
        ]
    })
}

fn translate_tool_call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "astra_snapshot" => Ok(json!({
            "cmd": "snapshot",
            "filter": args.get("filter").and_then(Value::as_str),
            "interactive_only": args.get("interactive_only").and_then(Value::as_bool).unwrap_or(false),
        })),
        "astra_act" => Ok(json!({
            "cmd": "act",
            "ref_id": args.get("ref_id").and_then(Value::as_str).unwrap_or(""),
            "action": args.get("action").and_then(Value::as_str).unwrap_or("click"),
            "text": args.get("text").and_then(Value::as_str),
            "dx": args.get("dx").and_then(Value::as_f64),
            "dy": args.get("dy").and_then(Value::as_f64),
        })),
        "astra_audit" => Ok(json!({ "cmd": "audit" })),
        "astra_expect" => Ok(json!({
            "cmd": "expect",
            "assertion": args.get("assertion").and_then(Value::as_str).unwrap_or("exists"),
            "query": args.get("query").and_then(Value::as_str),
            "count": args.get("count").and_then(Value::as_u64),
        })),
        "astra_trace" => Ok(json!({ "cmd": "trace" })),
        "astra_click_label" => Ok(json!({
            "cmd": "click_label",
            "label": args.get("label").and_then(Value::as_str).unwrap_or(""),
        })),
        "astra_key_down" => Ok(json!({
            "cmd": "key_down",
            "key": args.get("key").and_then(Value::as_str).unwrap_or(""),
            "primary": args.get("primary").and_then(Value::as_bool).unwrap_or(false),
            "shift": args.get("shift").and_then(Value::as_bool).unwrap_or(false),
            "alt": args.get("alt").and_then(Value::as_bool).unwrap_or(false),
        })),
        "astra_resize" => Ok(json!({
            "cmd": "resize",
            "width": args.get("width").and_then(Value::as_f64).unwrap_or(800.0),
            "height": args.get("height").and_then(Value::as_f64).unwrap_or(600.0),
        })),
        "astra_metrics" => Ok(json!({ "cmd": "get_metrics" })),
        other => Err(format!("unknown tool: {other}")),
    }
}

fn handle_rpc(port: u16, req: &Value) -> Option<Value> {
    let id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "astra-mcp", "version": env!("CARGO_PKG_VERSION") }
        }),
        "tools/list" => tool_list(),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(json!({}));
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match translate_tool_call(name, &args).and_then(|cmd| send_to_app(port, &cmd)) {
                Ok(resp) => {
                    let text = resp
                        .get("text")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| {
                            resp.get("snapshot").and_then(Value::as_str).map(|s| {
                                let msg = resp.get("message").and_then(Value::as_str).unwrap_or("ok");
                                format!("{msg}\n\n{s}")
                            })
                        })
                        .unwrap_or_else(|| serde_json::to_string_pretty(&resp).unwrap_or_default());
                    json!({ "content": [{ "type": "text", "text": text }] })
                }
                Err(err) => json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": err }]
                }),
            }
        }
        _ => json!({}),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn main() {
    let port = std::env::var("ASTRA_DEVTOOLS_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(7878);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(resp) = handle_rpc(port, &req) {
            if let Ok(text) = serde_json::to_string(&resp) {
                let _ = writeln!(out, "{text}");
                let _ = out.flush();
            }
        }
    }
}
