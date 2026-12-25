//! Record, edit, and replay end-to-end UI tests (inspired by `iced`'s `tester` / `.ice` files).
//!
//! A [`Recording`] is a list of input [`Step`]s and [`Expect`]ations stored in a small
//! human-editable text format (`# comment`, one step per line). [`Recording::play`] drives a
//! [`TestScene`] with real normalized input and reports every failed expectation.
//!
//! ```text
//! astra-ice 1
//! size 320 80
//! click 40 20
//! expect action save
//! expect label Saved
//! ```

use crate::events::{KeyMods, UiEvent};
use crate::prelude::{Constraints, View};
use crate::testing::TestScene;
use crate::text_input::TextInputEvent;
use astra_render::DisplayList;
use astra_widgets::ScrollPhase;

/// One recorded input step.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Move(f32, f32),
    Down(f32, f32),
    Up,
    Click(f32, f32),
    Scroll { x: f32, y: f32, dx: f32, dy: f32 },
    Key { key: String, mods: KeyMods },
    Text(String),
}

/// Assertion evaluated after the preceding steps.
#[derive(Debug, Clone, PartialEq)]
pub enum Expect {
    /// A semantic node with exactly this label exists.
    Label(String),
    /// No semantic node has this label.
    NoLabel(String),
    /// Some step since the previous `Action` check produced this action id.
    Action(String),
    /// The display list hashes to this value (golden snapshot).
    Snapshot(u64),
    /// The frame rasterized by the renderer passed to [`Recording::play_with`] hashes to this value.
    Pixels(u64),
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Step(Step),
    Expect(Expect),
}

/// FNV-1a hash of a display list's debug form; stable across runs for identical frames.
#[must_use]
pub fn snapshot_hash(list: &DisplayList) -> u64 {
    format!("{list:?}")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// Outcome of [`Recording::play`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayReport {
    pub steps_run: usize,
    pub expectations_checked: usize,
    pub failures: Vec<String>,
}

impl PlayReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

/// An ordered, replayable UI interaction script.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub size: (f32, f32),
    items: Vec<Item>,
}

fn mods_to_text(m: KeyMods) -> String {
    [(m.primary, "primary"), (m.shift, "shift"), (m.alt, "alt")]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| *n)
        .collect::<Vec<_>>()
        .join("+")
}

fn parse_mods(s: &str) -> KeyMods {
    KeyMods {
        primary: s.split('+').any(|m| m == "primary"),
        shift: s.split('+').any(|m| m == "shift"),
        alt: s.split('+').any(|m| m == "alt"),
    }
}

impl Recording {
    #[must_use]
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            size: (width, height),
            items: Vec::new(),
        }
    }

    pub fn step(&mut self, step: Step) -> &mut Self {
        self.items.push(Item::Step(step));
        self
    }

    pub fn expect(&mut self, expect: Expect) -> &mut Self {
        self.items.push(Item::Expect(expect));
        self
    }

    /// Records a live [`UiEvent`] (events with no textual form are ignored).
    pub fn record(&mut self, event: &UiEvent) -> &mut Self {
        let step = match event {
            UiEvent::PointerMove { x, y } => Some(Step::Move(*x, *y)),
            UiEvent::PointerDown { x, y } => Some(Step::Down(*x, *y)),
            UiEvent::PointerUp => Some(Step::Up),
            UiEvent::Scroll { x, y, dx, dy, .. } => Some(Step::Scroll {
                x: *x,
                y: *y,
                dx: *dx,
                dy: *dy,
            }),
            UiEvent::KeyDown { key, mods } => Some(Step::Key {
                key: key.clone(),
                mods: *mods,
            }),
            UiEvent::Text(TextInputEvent::Insert(s)) => Some(Step::Text(s.clone())),
            _ => None,
        };
        if let Some(s) = step {
            self.items.push(Item::Step(s));
        }
        self
    }

    /// Serializes to the line-based `.ice`-style text format.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = format!("astra-ice 1\nsize {} {}\n", self.size.0, self.size.1);
        for item in &self.items {
            let line = match item {
                Item::Step(Step::Move(x, y)) => format!("move {x} {y}"),
                Item::Step(Step::Down(x, y)) => format!("down {x} {y}"),
                Item::Step(Step::Up) => "up".to_string(),
                Item::Step(Step::Click(x, y)) => format!("click {x} {y}"),
                Item::Step(Step::Scroll { x, y, dx, dy }) => format!("scroll {x} {y} {dx} {dy}"),
                Item::Step(Step::Key { key, mods }) => format!("key {key} {}", mods_to_text(*mods))
                    .trim_end()
                    .to_string(),
                Item::Step(Step::Text(t)) => format!("text {t}"),
                Item::Expect(Expect::Label(l)) => format!("expect label {l}"),
                Item::Expect(Expect::NoLabel(l)) => format!("expect no-label {l}"),
                Item::Expect(Expect::Action(a)) => format!("expect action {a}"),
                Item::Expect(Expect::Snapshot(h)) => format!("expect snapshot {h:016x}"),
                Item::Expect(Expect::Pixels(h)) => format!("expect pixels {h:016x}"),
            };
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    /// Parses the text format produced by [`Recording::to_text`].
    pub fn parse(src: &str) -> Result<Self, String> {
        let mut rec = Self::new(320.0, 240.0);
        let num = |s: Option<&str>, n: usize| -> Result<f32, String> {
            s.ok_or_else(|| format!("missing number #{n}"))?
                .parse::<f32>()
                .map_err(|e| e.to_string())
        };
        for (no, raw) in src.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("astra-ice") {
                continue;
            }
            let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
            let mut args = rest.split_whitespace();
            let err = |e: String| format!("line {}: {e}", no + 1);
            match cmd {
                "size" => {
                    rec.size = (
                        num(args.next(), 1).map_err(err)?,
                        num(args.next(), 2).map_err(err)?,
                    )
                }
                "move" | "down" | "click" => {
                    let (x, y) = (
                        num(args.next(), 1).map_err(err)?,
                        num(args.next(), 2).map_err(err)?,
                    );
                    rec.step(match cmd {
                        "move" => Step::Move(x, y),
                        "down" => Step::Down(x, y),
                        _ => Step::Click(x, y),
                    });
                }
                "up" => {
                    rec.step(Step::Up);
                }
                "scroll" => {
                    let v: Result<Vec<f32>, String> =
                        (1..=4).map(|i| num(args.next(), i)).collect();
                    let v = v.map_err(err)?;
                    rec.step(Step::Scroll {
                        x: v[0],
                        y: v[1],
                        dx: v[2],
                        dy: v[3],
                    });
                }
                "key" => {
                    let key = args
                        .next()
                        .ok_or_else(|| err("missing key".into()))?
                        .to_string();
                    rec.step(Step::Key {
                        key,
                        mods: parse_mods(args.next().unwrap_or("")),
                    });
                }
                "text" => {
                    rec.step(Step::Text(rest.to_string()));
                }
                "expect" => {
                    let (kind, value) = rest.split_once(' ').unwrap_or((rest, ""));
                    rec.expect(match kind {
                        "label" => Expect::Label(value.to_string()),
                        "no-label" => Expect::NoLabel(value.to_string()),
                        "action" => Expect::Action(value.to_string()),
                        "snapshot" => Expect::Snapshot(
                            u64::from_str_radix(value.trim(), 16)
                                .map_err(|e| err(e.to_string()))?,
                        ),
                        "pixels" => Expect::Pixels(
                            u64::from_str_radix(value.trim(), 16)
                                .map_err(|e| err(e.to_string()))?,
                        ),
                        other => return Err(err(format!("unknown expectation `{other}`"))),
                    });
                }
                other => return Err(err(format!("unknown command `{other}`"))),
            }
        }
        Ok(rec)
    }

    /// Replays every item against a fresh scene built from `build`, collecting failures.
    ///
    /// `Pixels` expectations fail here because no renderer is supplied; use [`Self::play_with`].
    pub fn play<V: View>(&self, build: impl FnMut() -> V) -> PlayReport {
        self.play_with(build, |_| None)
    }

    /// Like [`Self::play`], with `pixels` rasterizing a frame to a hash for `Pixels` expectations
    /// (e.g. `astra_render_software::RgbaCanvas::pixel_hash`).
    pub fn play_with<V: View>(
        &self,
        mut build: impl FnMut() -> V,
        mut pixels: impl FnMut(&DisplayList) -> Option<u64>,
    ) -> PlayReport {
        let mut scene = TestScene::new(Constraints {
            max_width: self.size.0,
            max_height: self.size.1,
        });
        let mut report = PlayReport::default();
        let mut pending_actions: Vec<String> = Vec::new();
        scene.render(build());
        for item in &self.items {
            match item {
                Item::Step(step) => {
                    report.steps_run += 1;
                    pending_actions.extend(apply(&mut scene, step));
                    scene.render(build());
                }
                Item::Expect(expect) => {
                    report.expectations_checked += 1;
                    let snap = scene.render(build());
                    let failure = match expect {
                        Expect::Label(l) if snap.get_by_label(l).is_none() => {
                            Some(format!("expected label `{l}` to exist"))
                        }
                        Expect::NoLabel(l) if snap.get_by_label(l).is_some() => {
                            Some(format!("expected label `{l}` to be absent"))
                        }
                        Expect::Action(a) => {
                            let hit = pending_actions.contains(a);
                            let seen = std::mem::take(&mut pending_actions);
                            (!hit).then(|| format!("expected action `{a}`, saw {seen:?}"))
                        }
                        Expect::Snapshot(h) if snapshot_hash(&snap.display_list) != *h => {
                            Some(format!(
                                "snapshot mismatch: expected {h:016x}, got {:016x}",
                                snapshot_hash(&snap.display_list)
                            ))
                        }
                        Expect::Pixels(h) => match pixels(&snap.display_list) {
                            None => Some(
                                "pixels expectation needs a renderer (use play_with)".to_string(),
                            ),
                            Some(got) if got != *h => {
                                Some(format!("pixel mismatch: expected {h:016x}, got {got:016x}"))
                            }
                            Some(_) => None,
                        },
                        _ => None,
                    };
                    report.failures.extend(failure);
                }
            }
        }
        report
    }
}

fn apply(scene: &mut TestScene, step: &Step) -> Option<String> {
    let mut action = None;
    let mut send = |scene: &mut TestScene, e: UiEvent| {
        let out = scene.dispatch(e);
        if out.action.is_some() {
            action = out.action;
        }
    };
    match step {
        Step::Move(x, y) => send(scene, UiEvent::PointerMove { x: *x, y: *y }),
        Step::Down(x, y) => send(scene, UiEvent::PointerDown { x: *x, y: *y }),
        Step::Up => send(scene, UiEvent::PointerUp),
        Step::Click(x, y) => {
            send(scene, UiEvent::PointerDown { x: *x, y: *y });
            send(scene, UiEvent::PointerUp);
        }
        Step::Scroll { x, y, dx, dy } => {
            send(
                scene,
                UiEvent::Scroll {
                    x: *x,
                    y: *y,
                    dx: *dx,
                    dy: *dy,
                    phase: ScrollPhase::Moved,
                },
            );
        }
        Step::Key { key, mods } => send(
            scene,
            UiEvent::KeyDown {
                key: key.clone(),
                mods: *mods,
            },
        ),
        Step::Text(t) => send(scene, UiEvent::Text(TextInputEvent::Insert(t.clone()))),
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn app() -> impl View {
        button("Save").on_click_id("save")
    }

    #[test]
    fn recording_roundtrips_text_and_replays_with_expectations() {
        let mut probe = TestScene::new(Constraints {
            max_width: 320.0,
            max_height: 80.0,
        });
        let snap = probe.render(app());
        let rect = snap.hit_targets[0].rect;
        let (cx, cy) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let hash = snapshot_hash(&snap.display_list);

        let mut rec = Recording::new(320.0, 80.0);
        rec.expect(Expect::Label("Save".into()))
            .expect(Expect::Snapshot(hash))
            .record(&UiEvent::PointerDown { x: cx, y: cy })
            .record(&UiEvent::PointerUp)
            .expect(Expect::Action("save".into()))
            .step(Step::Key {
                key: "Tab".into(),
                mods: KeyMods {
                    shift: true,
                    ..KeyMods::default()
                },
            })
            .expect(Expect::NoLabel("Missing".into()));

        let parsed = Recording::parse(&rec.to_text()).expect("parse");
        assert_eq!(parsed, rec);
        let report = parsed.play(app);
        assert!(report.passed(), "{:?}", report.failures);
        assert_eq!((report.steps_run, report.expectations_checked), (3, 4));

        let mut bad = Recording::new(320.0, 80.0);
        bad.expect(Expect::Label("Nope".into()))
            .expect(Expect::Action("save".into()));
        assert_eq!(bad.play(app).failures.len(), 2);
        assert!(Recording::parse("bogus 1").is_err());
    }
}
