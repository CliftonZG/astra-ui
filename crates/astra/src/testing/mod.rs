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
use std::time::Duration;

mod preview;
pub use preview::{PreviewCell, PreviewCellsExt, PreviewEnv, PreviewMatrix, ThemeVariant};

/// Absolute ceiling on sub-steps for the bounded time drivers, guarding against a
/// zero or sub-nanosecond `step` so a driver can never spin unbounded (`max` is the
/// primary bound; this only backstops pathological inputs).
const MAX_ADVANCE_STEPS: u64 = 100_000;

/// Zero-work frame profile used when an unmounted scene is advanced (refresh yields
/// nothing). Mirrors `host.refresh(..) == None`: no styles, layouts, paints, or bytes.
const fn empty_profile() -> FrameProfile {
    FrameProfile {
        frame_index: 0,
        styles_recalculated: 0,
        layouts_recomputed: 0,
        nodes_repainted: 0,
        nodes_reused: 0,
        gpu_bytes: 0,
    }
}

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
                        bounds: targets.iter().find(|t| t.id == *id).map_or([0.0; 4], |t| {
                            [t.rect.x, t.rect.y, t.rect.width, t.rect.height]
                        }),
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

    /// Clicks the node with semantic `label` AND runs the `on_click` closure the click resolves
    /// to, exactly as `astra-app` does on a real pointer click (dispatch → resolve action →
    /// `invoke_click_handler`). Use this to test `on_click(|| ..)` side effects; `click_label`
    /// alone only reports the action id and never runs the handler. Refreshes afterward so the
    /// closure's state writes are visible to the next `render`/`render_with`.
    ///
    /// Returns `true` when a closure handler was found and invoked for the resolved action.
    pub fn click_label_action(&mut self, label: &str) -> bool {
        let Some(action) = self.click_label(label).and_then(|o| o.action) else {
            return false;
        };
        self.invoke_action(&action)
    }

    /// Right-clicks the node with semantic `label` AND runs the `on_right_click` closure it
    /// resolves to, as `astra-app` does on a real secondary click. Returns `true` when a handler
    /// ran.
    pub fn right_click_label_action(&mut self, label: &str) -> bool {
        let Some((id, _)) = self
            .host
            .semantics
            .iter()
            .find(|(_, node)| node.label == label)
        else {
            return false;
        };
        let Some(rect) = self
            .host
            .hit_targets
            .targets()
            .iter()
            .find(|t| t.id == *id)
            .map(|t| t.rect)
        else {
            return false;
        };
        let outcome = self.dispatch(UiEvent::PointerSecondary {
            x: rect.x + rect.width / 2.,
            y: rect.y + rect.height / 2.,
        });
        match outcome.action {
            Some(action) => self.invoke_action(&action),
            None => false,
        }
    }

    /// Clicks the first target for `action` AND runs the closure it resolves to (see
    /// [`Self::click_label_action`]). Returns `true` when a handler ran.
    pub fn click_action_handler(&mut self, action: &str) -> bool {
        let Some(resolved) = self.click_action(action).and_then(|o| o.action) else {
            return false;
        };
        self.invoke_action(&resolved)
    }

    /// Runs the registered `on_click` closure for `action` (if any) and refreshes the scene so its
    /// state writes take effect. Returns whether a handler was found. Exposed for tests that
    /// already hold an action id and want to drive its handler without a synthetic pointer event.
    pub fn invoke_action(&mut self, action: &str) -> bool {
        let ran = astra_widgets::invoke_click_handler(action);
        if ran {
            self.host.refresh(self.constraints);
        }
        ran
    }

    /// Read a mounted text field / editor by its `field_id`. Convenience forwarding to the
    /// underlying `AstraApp` so form and composer tests do not reach through `host().app()`.
    #[must_use]
    pub fn field_value(&self, field_id: &str) -> Option<String> {
        self.host.app().field_value(field_id).map(str::to_owned)
    }

    /// Set a mounted field's text (resets selection/undo). Returns false for an unknown id.
    /// Refreshes so the change is visible to the next frame.
    pub fn set_field_value(&mut self, field_id: &str, value: impl Into<String>) -> bool {
        let ok = self.host.app_mut().set_field_value(field_id, value);
        if ok {
            self.host.refresh(self.constraints);
        }
        ok
    }

    /// Focus a mounted field by id. Returns false for an unknown id.
    pub fn focus_field(&mut self, field_id: &str) -> bool {
        let ok = self.host.app_mut().focus_field(field_id);
        if ok {
            self.host.refresh(self.constraints);
        }
        ok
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

    /// Advance caller-held animation/time by exactly `dt`, run `world` once, then re-render.
    ///
    /// The scene owns no clock: `world` is the caller's step hook. It receives `dt` and
    /// ticks the caller's own `Animatable`s / `AnimationClock` / `TimerScheduler`,
    /// returning `true` while anything is still animating. The harness feeds the exact
    /// `Duration` (no internal `f32` conversion, no wall-clock read) and re-renders via
    /// `host.refresh`, so the returned [`SceneSnapshot`] reflects the new values.
    ///
    /// ```
    /// use astra::prelude::*;
    /// use astra::testing::TestScene;
    /// use astra::animation::{Animatable, SpringSpec};
    /// use std::time::Duration;
    ///
    /// let mut scene = TestScene::new(Constraints { max_width: 240., max_height: 80. });
    /// let mut offset = Animatable::new(40.0_f32);
    /// offset.animate_to(0.0, SpringSpec::SNAPPY);
    /// let frame = scene.advance(Duration::from_nanos(16_666_667), |dt| offset.tick(dt.as_secs_f32()));
    /// assert_eq!(frame.constraints.max_width, 240.);
    /// ```
    pub fn advance(
        &mut self,
        dt: Duration,
        mut world: impl FnMut(Duration) -> bool,
    ) -> SceneSnapshot {
        world(dt);
        self.refresh_after_world()
    }

    /// Re-evaluate reactive bindings, then re-render at the current constraints.
    ///
    /// Shared by the `advance*` drivers so a caller-bound animated value (a signal patched
    /// inside `world`) reaches layout/paint, while an idle `world` that changes nothing
    /// yields a zero-work frame (`nodes_repainted == 0 && layouts_recomputed == 0`).
    fn refresh_after_world(&mut self) -> SceneSnapshot {
        self.host.sync_reactive_bindings();
        let profile = self
            .host
            .refresh(self.constraints)
            .unwrap_or_else(empty_profile);
        self.capture(profile)
    }

    /// Repeatedly advance by fixed `step` until `world` reports idle or `max` is reached.
    ///
    /// Returns `true` iff `world` returned `false` (settled) within the cap, `false` if the
    /// cap (`max` of accumulated time, or the internal iteration ceiling) was hit first. A
    /// never settling `world` therefore cannot hang the test. A zero `step` is misuse and
    /// returns `false` immediately rather than looping (no panic in a test hot path).
    ///
    /// ```
    /// use astra::prelude::*;
    /// use astra::testing::TestScene;
    /// use astra::animation::{Animatable, SpringSpec};
    /// use std::time::Duration;
    ///
    /// let mut scene = TestScene::new(Constraints { max_width: 240., max_height: 80. });
    /// let mut offset = Animatable::new(40.0_f32);
    /// offset.animate_to(0.0, SpringSpec::SNAPPY);
    /// let settled = scene.advance_until_idle(
    ///     Duration::from_nanos(16_666_667),
    ///     Duration::from_secs(2),
    ///     |dt| offset.tick(dt.as_secs_f32()),
    /// );
    /// assert!(settled);
    /// ```
    pub fn advance_until_idle(
        &mut self,
        step: Duration,
        max: Duration,
        mut world: impl FnMut(Duration) -> bool,
    ) -> bool {
        if step.is_zero() {
            return false;
        }
        let mut elapsed = Duration::ZERO;
        let mut iterations = 0u64;
        while elapsed < max && iterations < MAX_ADVANCE_STEPS {
            let still_running = world(step);
            let _ = self.refresh_after_world();
            elapsed = elapsed.saturating_add(step);
            iterations += 1;
            if !still_running {
                return true;
            }
        }
        false
    }

    /// Advance by fixed `step` until `predicate` holds on the fresh frame or `max` is reached.
    ///
    /// The predicate is evaluated on the [`SceneSnapshot`] captured after each step's
    /// re-render. Returns `true` iff the predicate held within the cap; `false` if the cap
    /// (`max` or the internal iteration ceiling) was hit first, so it never hangs. A zero
    /// `step` returns `false` immediately.
    ///
    /// ```
    /// use astra::prelude::*;
    /// use astra::testing::TestScene;
    /// use astra::animation::{Animatable, SpringSpec};
    /// use std::time::Duration;
    ///
    /// let mut scene = TestScene::new(Constraints { max_width: 240., max_height: 80. });
    /// let mut offset = Animatable::new(40.0_f32);
    /// offset.animate_to(0.0, SpringSpec::SNAPPY);
    /// let reached = scene.advance_until(
    ///     Duration::from_nanos(16_666_667),
    ///     Duration::from_secs(2),
    ///     |frame| frame.profile.nodes_repainted == 0,
    ///     |dt| offset.tick(dt.as_secs_f32()),
    /// );
    /// assert!(reached);
    /// ```
    pub fn advance_until(
        &mut self,
        step: Duration,
        max: Duration,
        mut predicate: impl FnMut(&SceneSnapshot) -> bool,
        mut world: impl FnMut(Duration) -> bool,
    ) -> bool {
        if step.is_zero() {
            return false;
        }
        let mut elapsed = Duration::ZERO;
        let mut iterations = 0u64;
        while elapsed < max && iterations < MAX_ADVANCE_STEPS {
            world(step);
            let snapshot = self.refresh_after_world();
            elapsed = elapsed.saturating_add(step);
            iterations += 1;
            if predicate(&snapshot) {
                return true;
            }
        }
        false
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
