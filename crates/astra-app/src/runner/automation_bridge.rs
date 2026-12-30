//! Opt-in browser-use-style automation bridge wired into [`astra_app`](crate) via `ASTRA_DEVTOOLS_PORT`.
//!
//! When `ASTRA_DEVTOOLS_PORT` is unset (the default), zero threads and zero sockets are created.
//! When set (e.g. `ASTRA_DEVTOOLS_PORT=7878`), binds a loopback-only [`DevtoolsServer`] whose waker
//! wakes the winit event loop only when a command arrives.

use astra::events::{KeyMods, PointerButton, UiEvent};
use astra::AstraApp;
use astra_devtools::{
    audit_elements, diff_snapshots, format_diff_text, format_snapshot_text, AutomationCommand,
    AutomationHandler, AutomationNode, AutomationResponse, DevtoolsServer, SnapshotElement,
    TraceEntry,
};
use astra_widgets::View;
use std::collections::BTreeMap;

type RefMap = BTreeMap<String, (u64, [f32; 4])>;

const MAX_TRACE_ENTRIES: usize = 50;

/// Maps short snapshot refs (`"e1"`, `"e2"`, ...) to live node IDs and centers.
#[derive(Default)]
pub(crate) struct AutomationState {
    server: Option<DevtoolsServer>,
    refs: RefMap,
    trace: Vec<TraceEntry>,
}

impl AutomationState {
    pub(crate) fn record_trace(&mut self, entry: TraceEntry) {
        if self.trace.len() >= MAX_TRACE_ENTRIES {
            self.trace.remove(0);
        }
        self.trace.push(entry);
    }
    pub(crate) fn from_env() -> Self {
        let port = std::env::var("ASTRA_DEVTOOLS_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok());
        let Some(port) = port else {
            return Self::default();
        };
        let server = match DevtoolsServer::bind_loopback_with_waker(port, crate::wake::wake) {
            Ok(srv) => {
                eprintln!("[astra-devtools] listening on {}", srv.addr());
                Some(srv)
            }
            Err(err) => {
                eprintln!("[astra-devtools] failed to bind 127.0.0.1:{port}: {err}");
                None
            }
        };
        Self {
            server,
            refs: BTreeMap::new(),
            trace: Vec::new(),
        }
    }

    pub(crate) fn has_server(&self) -> bool {
        self.server.is_some()
    }
}

mod capture;
mod snapshot;
use snapshot::build_snapshot;

impl<V: View, B: FnMut() -> V> crate::ManagedApp<B> {
    pub(crate) fn poll_devtools(&mut self) {
        let Some(server) = self.automation.server.take() else {
            return;
        };
        let mut handler = LiveAutomationHost { app: self };
        let _ = server.poll(&mut handler);
        self.automation.server = Some(server);
    }
}

struct LiveAutomationHost<'a, B> {
    app: &'a mut crate::ManagedApp<B>,
}

impl<V: View, B: FnMut() -> V> LiveAutomationHost<'_, B> {
    fn click_center(&mut self, bounds: [f32; 4]) -> Option<String> {
        let cx = bounds[0] + bounds[2] * 0.5;
        let cy = bounds[1] + bounds[3] * 0.5;
        self.app.dispatch(UiEvent::PointerMove { x: cx, y: cy });
        let out = self.app.dispatch(UiEvent::PointerButtonDown {
            x: cx,
            y: cy,
            button: PointerButton::Primary,
            click_count: 1,
        });
        self.app.dispatch(UiEvent::PointerUp);
        out.action
    }
}

impl<V: View, B: FnMut() -> V> AutomationHandler for LiveAutomationHost<'_, B> {
    fn handle_command(&mut self, cmd: AutomationCommand) -> AutomationResponse {
        match cmd {
            AutomationCommand::Snapshot {
                filter,
                interactive_only,
            } => {
                let (elements, refs) =
                    build_snapshot(&self.app.astra, self.app.size, filter.as_deref(), interactive_only);
                self.app.automation.refs = refs;
                let text = format_snapshot_text(&self.app.config.title, self.app.size, &elements);
                AutomationResponse::Snapshot { text, elements }
            }
            AutomationCommand::Audit => {
                let (elements, _) = build_snapshot(&self.app.astra, self.app.size, None, false);
                let issues = audit_elements(self.app.size, &elements);
                AutomationResponse::Audit { issues }
            }
            AutomationCommand::Act {
                ref_id,
                action,
                text,
                dx,
                dy,
            } => {
                let Some(&(_id, bounds)) = self.app.automation.refs.get(&ref_id) else {
                    return AutomationResponse::NotFound { query: ref_id };
                };
                let (before, _) = build_snapshot(&self.app.astra, self.app.size, None, false);
                let cx = bounds[0] + bounds[2] * 0.5;
                let cy = bounds[1] + bounds[3] * 0.5;
                // Settle hover state before capturing baseline display list so pure hover tint
                // changes never masquerade as a button-click visual update.
                self.app.dispatch(UiEvent::PointerMove { x: cx, y: cy });
                let dl_before = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    format!("{:?}", self.app.astra.display_list().commands).hash(&mut h);
                    h.finish()
                };
                let mut fired_id: Option<String> = None;
                let msg = match action.as_str() {
                    "click" | "toggle" | "focus" => {
                        fired_id = self.click_center(bounds);
                        format!(
                            "{action} {ref_id} (action={})",
                            fired_id.as_deref().unwrap_or("none")
                        )
                    }
                    "double_click" => {
                        let out = self.app.dispatch(UiEvent::PointerButtonDown {
                            x: cx,
                            y: cy,
                            button: PointerButton::Primary,
                            click_count: 2,
                        });
                        fired_id = out.action;
                        self.app.dispatch(UiEvent::PointerUp);
                        format!("double_click {ref_id}")
                    }
                    "right_click" => {
                        let out = self.app.dispatch(UiEvent::PointerButtonDown {
                            x: cx,
                            y: cy,
                            button: PointerButton::Secondary,
                            click_count: 1,
                        });
                        fired_id = out.action;
                        format!("right_click {ref_id}")
                    }
                    "drag" => {
                        let ddx = dx.unwrap_or(40.0);
                        let ddy = dy.unwrap_or(0.0);
                        self.app.dispatch(UiEvent::PointerDown { x: cx, y: cy });
                        self.app.dispatch(UiEvent::PointerMove {
                            x: cx + ddx,
                            y: cy + ddy,
                        });
                        self.app.dispatch(UiEvent::PointerUp);
                        format!("dragged {ref_id} by ({ddx:.0}, {ddy:.0})")
                    }
                    "hover" => {
                        format!("hovered {ref_id}")
                    }
                    "type" => {
                        fired_id = self.click_center(bounds);
                        let payload = text.unwrap_or_default();
                        self.app.dispatch(UiEvent::Text(
                            astra::text_input::TextInputEvent::Insert(payload.clone()),
                        ));
                        format!("typed {} chars into {ref_id}", payload.chars().count())
                    }
                    "scroll" => {
                        self.app.dispatch(UiEvent::Scroll {
                            x: cx,
                            y: cy,
                            dx: dx.unwrap_or(0.0),
                            dy: dy.unwrap_or(-120.0),
                            phase: astra_widgets::ScrollPhase::Moved,
                        });
                        format!("scrolled {ref_id}")
                    }
                    other => {
                        return AutomationResponse::Error {
                            message: format!("unsupported action '{other}'"),
                        };
                    }
                };
                let (elements, refs) = build_snapshot(&self.app.astra, self.app.size, None, false);
                let dl_after = {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    format!("{:?}", self.app.astra.display_list().commands).hash(&mut h);
                    h.finish()
                };
                let mut diff = diff_snapshots(&before, &elements);
                diff.display_list_changed = dl_after != dl_before;
                self.app.automation.record_trace(TraceEntry {
                    action: action.clone(),
                    target: ref_id.clone(),
                    fired_action_id: fired_id,
                    change_count: diff.entries.len(),
                });
                self.app.automation.refs = refs;
                let diff_text = format_diff_text(&diff);
                let snapshot =
                    format_snapshot_text(&self.app.config.title, self.app.size, &elements);
                AutomationResponse::ActionResult {
                    message: format!("{msg}\n{diff_text}"),
                    snapshot,
                    diff: Some(diff),
                }
            }
            AutomationCommand::Expect {
                assertion,
                query,
                count,
            } => {
                let (elements, _) = build_snapshot(&self.app.astra, self.app.size, None, false);
                let q = query.as_deref().unwrap_or("").to_ascii_lowercase();
                let matches: Vec<&SnapshotElement> = elements
                    .iter()
                    .filter(|e| {
                        q.is_empty()
                            || e.label.to_ascii_lowercase().contains(&q)
                            || e.role.contains(&q)
                            || e.ref_id == q
                    })
                    .collect();
                let (passed, detail) = match assertion.as_str() {
                    "exists" => (!matches.is_empty(), format!("matched {} element(s)", matches.len())),
                    "not_exists" => (matches.is_empty(), format!("matched {} element(s)", matches.len())),
                    "focused" => (matches.iter().any(|e| e.focused), "checked focused state".into()),
                    "selected" => (matches.iter().any(|e| e.selected), "checked selected state".into()),
                    "checked" => (matches.iter().any(|e| e.checked == Some(true)), "checked checked state".into()),
                    "disabled" => (matches.iter().any(|e| e.disabled), "checked disabled state".into()),
                    "enabled" => (matches.iter().any(|e| !e.disabled), "checked enabled state".into()),
                    "min_count" => {
                        let min = count.unwrap_or(1);
                        (matches.len() >= min, format!("found {}, expected >= {min}", matches.len()))
                    }
                    "max_count" => {
                        let max = count.unwrap_or(0);
                        (matches.len() <= max, format!("found {}, expected <= {max}", matches.len()))
                    }
                    other => (false, format!("unknown assertion '{other}'")),
                };
                AutomationResponse::ExpectResult { passed, detail }
            }
            AutomationCommand::Trace => AutomationResponse::Trace {
                entries: self.app.automation.trace.clone(),
            },
            AutomationCommand::QueryNodes { filter } => {
                let (elements, _) =
                    build_snapshot(&self.app.astra, self.app.size, filter.as_deref(), false);
                let nodes = elements
                    .into_iter()
                    .map(|e| AutomationNode {
                        id: e.id,
                        role: e.role,
                        label: e.label,
                        bounds: e.bounds,
                        focused: e.focused,
                    })
                    .collect();
                AutomationResponse::Nodes { nodes }
            }
            AutomationCommand::ClickLabel { label } => {
                let (elements, _) = build_snapshot(&self.app.astra, self.app.size, None, false);
                let found = elements
                    .iter()
                    .find(|e| e.label.contains(&label))
                    .map(|e| e.bounds);
                match found {
                    Some(bounds) => {
                        let _ = self.click_center(bounds);
                        AutomationResponse::Ok {
                            message: format!("clicked '{label}'"),
                        }
                    }
                    None => AutomationResponse::NotFound { query: label },
                }
            }
            AutomationCommand::InputText { text } => {
                self.app
                    .dispatch(UiEvent::Text(astra::text_input::TextInputEvent::Insert(
                        text,
                    )));
                AutomationResponse::Ok {
                    message: "text injected".into(),
                }
            }
            AutomationCommand::KeyDown {
                key,
                primary,
                shift,
                alt,
            } => {
                self.app.dispatch(UiEvent::KeyDown {
                    key: key.clone(),
                    mods: KeyMods {
                        primary,
                        shift,
                        alt,
                    },
                });
                AutomationResponse::Ok {
                    message: format!("key_down '{key}'"),
                }
            }
            AutomationCommand::Scroll { x, y, dx, dy } => {
                self.app.dispatch(UiEvent::Scroll {
                    x,
                    y,
                    dx,
                    dy,
                    phase: astra_widgets::ScrollPhase::Moved,
                });
                AutomationResponse::Ok {
                    message: format!("scrolled ({dx}, {dy})"),
                }
            }
            AutomationCommand::Resize { width, height } => {
                self.app.size = (width.max(1.0), height.max(1.0));
                self.app.render_now();
                AutomationResponse::Ok {
                    message: format!("resized to {width:.0}x{height:.0}"),
                }
            }
            AutomationCommand::GetMetrics => AutomationResponse::Metrics {
                node_count: self.app.astra.semantics.len(),
                frame_ms: self.app.last_frame_ms,
                hit_target_count: self.app.astra.hit_targets.len(),
            },
            AutomationCommand::CaptureScreenshot { path, scale } => {
                capture::screenshot(self.app, path, scale)
                    .unwrap_or_else(|message| AutomationResponse::Error { message })
            }
        }
    }
}
