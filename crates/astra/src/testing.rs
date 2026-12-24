//! Headless scenes for component tests and developer previews.
//!
//! Uses the real retained layout, paint and input paths without a window. Fonts
//! are explicit: load pinned fonts through `scene.host.text_engine` when testing
//! shaping. Display commands are not a substitute for GPU pixel or native IME tests.
//!
//! ```
//! use astra::prelude::*;
//! use astra::testing::TestScene;
//!
//! let mut scene = TestScene::new(Constraints { max_width: 320., max_height: 80. });
//! let frame = scene.render(button("Save").on_click_id("save"));
//! assert_eq!(frame.hit_targets.len(), 1);
//! assert_eq!(scene.click_action("save").unwrap().action.as_deref(), Some("save"));
//! ```
use crate::hit_test::HitTarget;
use crate::host::DeclarativeHost;
use crate::prelude::{Constraints, EventOutcome, UiEvent, View};
use crate::reconcile::ReconcileStats;
use crate::text_input::TextInputEvent;
use astra_devtools::{
    AutomationCommand, AutomationHandler, AutomationNode, AutomationResponse, FrameProfile,
};
use astra_platform::{SemanticsNode, SemanticsRole};
use astra_render::DisplayList;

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
                Some(_) => AutomationResponse::Ok { message: format!("clicked {label}") },
                None => AutomationResponse::NotFound { query: label },
            },
            AutomationCommand::InputText { text } => {
                let out = self.dispatch(UiEvent::Text(TextInputEvent::Insert(text)));
                if out.handled {
                    AutomationResponse::Ok { message: "text inserted".into() }
                } else {
                    AutomationResponse::Error { message: "no focused text field".into() }
                }
            }
            AutomationCommand::Resize { width, height } => {
                match self.resize(Constraints { max_width: width, max_height: height }) {
                    Some(_) => AutomationResponse::Ok { message: format!("resized to {width}x{height}") },
                    None => AutomationResponse::Error { message: "scene is not mounted".into() },
                }
            }
            AutomationCommand::GetMetrics => AutomationResponse::Metrics {
                node_count: self.host.semantics.iter().count(),
                frame_ms: 0.0,
                hit_target_count: self.host.hit_targets.targets().len(),
            },
        }
    }
}

/// Detached observations from a single rendered frame; later edits cannot mutate them.
#[derive(Debug, Clone)]
pub struct SceneSnapshot {
    pub constraints: Constraints,
    pub display_list: DisplayList,
    pub hit_targets: Vec<HitTarget>,
    pub semantics: Vec<SemanticsNode>,
    pub focused: Option<u64>,
    pub profile: FrameProfile,
    pub reconcile: ReconcileStats,
}

impl SceneSnapshot {
    /// Finds the first semantic node whose label equals `label` (`kittest`-style query).
    #[must_use]
    pub fn get_by_label(&self, label: &str) -> Option<&SemanticsNode> {
        self.semantics.iter().find(|n| n.label == label)
    }

    /// Finds all semantic nodes matching `role`.
    #[must_use]
    pub fn get_all_by_role(&self, role: SemanticsRole) -> Vec<&SemanticsNode> {
        self.semantics.iter().filter(|n| n.role == role).collect()
    }

    /// Finds the first semantic node matching both `role` and exact `label`.
    #[must_use]
    pub fn get_by_role_and_label(
        &self,
        role: SemanticsRole,
        label: &str,
    ) -> Option<&SemanticsNode> {
        self.semantics
            .iter()
            .find(|n| n.role == role && n.label == label)
    }
}

/// An explicitly sized, retained component scene with no platform event loop.
pub struct TestScene {
    pub host: DeclarativeHost,
    constraints: Constraints,
}

impl TestScene {
    /// Starts with the default dark theme, heuristic text metrics and memory clipboard.
    #[must_use]
    pub fn new(constraints: Constraints) -> Self {
        Self {
            host: DeclarativeHost::default(),
            constraints,
        }
    }

    /// First call mounts; later calls reconcile. No background pumping or sleeps.
    pub fn render(&mut self, view: impl View) -> SceneSnapshot {
        let profile = self.host.reconcile(view, self.constraints);
        self.capture(profile)
    }

    /// Build inside the host's reload scope, then return the same frame observations.
    pub fn render_with<V: View>(&mut self, build: impl FnOnce() -> V) -> SceneSnapshot {
        let profile = self.host.render(self.constraints, build);
        self.capture(profile)
    }

    /// Refresh a mounted scene at new logical dimensions without rebuilding its view.
    pub fn resize(&mut self, constraints: Constraints) -> Option<SceneSnapshot> {
        self.constraints = constraints;
        let profile = self.host.refresh(constraints)?;
        Some(self.capture(profile))
    }

    /// Route actual normalized input and refresh if it dirties retained state.
    /// Domain actions are returned to the test; the harness never simulates a handler.
    pub fn dispatch(&mut self, event: UiEvent) -> EventOutcome {
        let outcome = self.host.dispatch_event(event);
        if outcome.needs_redraw {
            self.host.refresh(self.constraints);
        }
        outcome
    }

    /// Click the center of the first laid-out target for this action.
    /// Returns `None` if it has no hit target in the current frame.
    pub fn click_action(&mut self, action: &str) -> Option<EventOutcome> {
        let rect = self
            .host
            .hit_targets
            .targets()
            .iter()
            .find(|target| target.action.as_deref() == Some(action))?
            .rect;
        let outcome = self.dispatch(UiEvent::PointerDown {
            x: rect.x + rect.width / 2.,
            y: rect.y + rect.height / 2.,
        });
        self.dispatch(UiEvent::PointerUp);
        Some(outcome)
    }

    /// Clicks the center of the first node whose semantic label matches `label` (`kittest`-style).
    pub fn click_label(&mut self, label: &str) -> Option<EventOutcome> {
        let id = self
            .host
            .semantics
            .iter()
            .find(|(_, node)| node.label == label)
            .map(|(id, _)| *id)?;
        let rect = self
            .host
            .hit_targets
            .targets()
            .iter()
            .find(|t| t.id == id)?
            .rect;
        let outcome = self.dispatch(UiEvent::PointerDown {
            x: rect.x + rect.width / 2.,
            y: rect.y + rect.height / 2.,
        });
        self.dispatch(UiEvent::PointerUp);
        Some(outcome)
    }

    /// Deterministically refreshes layout/state until no further redraw is needed (up to `max_passes`).
    ///
    /// Inspired by Floem's `settle.rs` to eliminate sleep-based flakiness in headless UI tests.
    pub fn settle(&mut self, max_passes: usize) -> usize {
        let mut passes = 0usize;
        while passes < max_passes {
            let Some(profile) = self.host.refresh(self.constraints) else {
                break;
            };
            passes += 1;
            if profile.nodes_repainted == 0 && profile.layouts_recomputed == 0 {
                break;
            }
        }
        passes
    }

    fn capture(&self, profile: FrameProfile) -> SceneSnapshot {
        SceneSnapshot {
            constraints: self.constraints,
            display_list: self.host.display_list().clone(),
            hit_targets: self.host.hit_targets.targets().to_vec(),
            semantics: self
                .host
                .semantics
                .iter()
                .map(|(_, node)| node.clone())
                .collect(),
            focused: self.host.hit_targets.focused_id(),
            profile,
            reconcile: self.host.last_reconcile_stats(),
        }
    }
}
