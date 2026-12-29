//! `astra_devtools::AutomationHandler` implementation for [`TestScene`].

use super::TestScene;
use crate::events::KeyMods;
use crate::prelude::{Constraints, UiEvent};
use crate::text_input::TextInputEvent;
use astra_devtools::{
    AutomationCommand, AutomationHandler, AutomationNode, AutomationResponse,
};
use astra_widgets::ScrollPhase;

/// Lets external tools (see `astra_devtools::DevtoolsServer`) inspect and drive a [`TestScene`].
///
/// The scene does not keep its `View`, so actions update retained state but the caller must
/// re-render to see new frames. `frame_ms` is reported as `0.0` (not measured here).
impl AutomationHandler for TestScene {
    fn handle_command(&mut self, cmd: AutomationCommand) -> AutomationResponse {
        match cmd {
            AutomationCommand::QueryNodes { filter } => {
                let focused = self.host.hit_targets.focused_id();
                let targets = self.host.hit_targets.targets();
                let nodes = self
                    .host
                    .semantics
                    .iter()
                    .filter(|(_, n)| filter.as_deref().is_none_or(|f| n.label.contains(f)))
                    .map(|(id, n)| AutomationNode {
                        id: *id,
                        role: format!("{:?}", n.role),
                        label: n.label.clone(),
                        bounds: targets
                            .iter()
                            .find(|t| t.id == *id)
                            .map_or([0.0; 4], |t| [t.rect.x, t.rect.y, t.rect.width, t.rect.height]),
                        focused: focused == Some(*id),
                    })
                    .collect();
                AutomationResponse::Nodes { nodes }
            }
            AutomationCommand::ClickLabel { label } => match self.click_label(&label) {
                Some(_) => AutomationResponse::Ok {
                    message: format!("clicked {label}"),
                },
                None => AutomationResponse::NotFound { query: label },
            },
            AutomationCommand::InputText { text } => {
                let out = self.dispatch(UiEvent::Text(TextInputEvent::Insert(text)));
                if out.handled {
                    AutomationResponse::Ok {
                        message: "text inserted".into(),
                    }
                } else {
                    AutomationResponse::Error {
                        message: "no focused text field".into(),
                    }
                }
            }
            AutomationCommand::Resize { width, height } => {
                match self.resize(Constraints {
                    max_width: width,
                    max_height: height,
                }) {
                    Some(_) => AutomationResponse::Ok {
                        message: format!("resized to {width}x{height}"),
                    },
                    None => AutomationResponse::Error {
                        message: "scene is not mounted".into(),
                    },
                }
            }
            AutomationCommand::GetMetrics => AutomationResponse::Metrics {
                node_count: self.host.semantics.iter().count(),
                frame_ms: 0.0,
                hit_target_count: self.host.hit_targets.targets().len(),
            },
            AutomationCommand::KeyDown {
                key,
                primary,
                shift,
                alt,
            } => {
                let out = self.dispatch(UiEvent::KeyDown {
                    key: key.clone(),
                    mods: KeyMods { primary, shift, alt },
                });
                if out.handled {
                    let message = match out.action {
                        Some(act) => format!("key {key} -> {act}"),
                        None => format!("key {key}"),
                    };
                    AutomationResponse::Ok { message }
                } else {
                    AutomationResponse::Error {
                        message: format!("key {key} was not handled"),
                    }
                }
            }
            AutomationCommand::Scroll { x, y, dx, dy } => {
                let out = self.dispatch(UiEvent::Scroll {
                    x,
                    y,
                    dx,
                    dy,
                    phase: ScrollPhase::Moved,
                });
                if out.handled {
                    AutomationResponse::Ok {
                        message: format!("scrolled ({dx}, {dy})"),
                    }
                } else {
                    AutomationResponse::Error {
                        message: format!("no scrollable container changed at ({x}, {y})"),
                    }
                }
            }
            AutomationCommand::CaptureScreenshot { path, scale } => {
                let scale = scale.unwrap_or(1.0).max(0.5);
                let dl = self.host.display_list().clone();
                let constraints = self.constraints;
                let Some(handler) = self.screenshot_handler.as_mut() else {
                    return AutomationResponse::Error {
                        message: "no screenshot renderer attached; call TestScene::with_screenshot_handler".into(),
                    };
                };
                match handler(&dl, constraints, scale, path.as_deref()) {
                    Ok(shot) => AutomationResponse::Screenshot {
                        width: shot.width,
                        height: shot.height,
                        pixel_hash: shot.pixel_hash,
                        path,
                    },
                    Err(message) => AutomationResponse::Error { message },
                }
            }
            AutomationCommand::Snapshot {
                filter,
                interactive_only,
            } => {
                let vp = (self.constraints.max_width, self.constraints.max_height);
                let filter_lc = filter.map(|s| s.to_ascii_lowercase());
                let mut elements = Vec::new();
                for (idx, (&id, node)) in self.host.app().semantics.iter().enumerate() {
                    let bounds = node
                        .bounds
                        .map(|[x, y, w, h]| [x as f32, y as f32, w as f32, h as f32])
                        .unwrap_or([0.0, 0.0, 0.0, 0.0]);
                    let has_hit = self.host.app().hit_targets.target_by_id(id).is_some();
                    let actions = if !node.state.disabled && has_hit {
                        vec!["click".to_owned(), "hover".to_owned()]
                    } else {
                        Vec::new()
                    };
                    if interactive_only && actions.is_empty() {
                        continue;
                    }
                    let role = format!("{:?}", node.role).to_ascii_lowercase();
                    if let Some(ref f) = filter_lc {
                        if !node.label.to_ascii_lowercase().contains(f) && !role.contains(f) {
                            continue;
                        }
                    }
                    elements.push(astra_devtools::SnapshotElement {
                        ref_id: format!("e{}", idx + 1),
                        id,
                        role,
                        label: node.label.clone(),
                        bounds,
                        focused: node.state.focused,
                        selected: node.state.selected.unwrap_or(false),
                        checked: node.state.checked,
                        disabled: node.state.disabled,
                        hovered: self.host.app().hit_targets.hovered_id() == Some(id),
                        clipped: bounds[0] < -1.0
                            || bounds[1] < -1.0
                            || bounds[0] + bounds[2] > vp.0 + 1.0
                            || bounds[1] + bounds[3] > vp.1 + 1.0,
                        actions,
                    });
                }
                let text = astra_devtools::format_snapshot_text("TestScene", vp, &elements);
                AutomationResponse::Snapshot { text, elements }
            }
            AutomationCommand::Audit => {
                let vp = (self.constraints.max_width, self.constraints.max_height);
                let elements = self
                    .host
                    .app()
                    .semantics
                    .iter()
                    .enumerate()
                    .map(|(idx, (&id, node))| {
                        let bounds = node
                            .bounds
                            .map(|[x, y, w, h]| [x as f32, y as f32, w as f32, h as f32])
                            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
                        let has_hit = self.host.app().hit_targets.target_by_id(id).is_some();
                        astra_devtools::SnapshotElement {
                            ref_id: format!("e{}", idx + 1),
                            id,
                            role: format!("{:?}", node.role).to_ascii_lowercase(),
                            label: node.label.clone(),
                            bounds,
                            focused: node.state.focused,
                            selected: node.state.selected.unwrap_or(false),
                            checked: node.state.checked,
                            disabled: node.state.disabled,
                            hovered: false,
                            clipped: false,
                            actions: if !node.state.disabled && has_hit {
                                vec!["click".to_owned()]
                            } else {
                                Vec::new()
                            },
                        }
                    })
                    .collect::<Vec<_>>();
                AutomationResponse::Audit {
                    issues: astra_devtools::audit_elements(vp, &elements),
                }
            }
            AutomationCommand::Act { ref_id, .. } => AutomationResponse::NotFound { query: ref_id },
            AutomationCommand::Expect { .. } => AutomationResponse::ExpectResult {
                passed: false,
                detail: "expect is supported on live astra-app windows".into(),
            },
            AutomationCommand::Trace => AutomationResponse::Trace {
                entries: Vec::new(),
            },
        }
    }
}
