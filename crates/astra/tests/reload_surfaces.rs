#![cfg(feature = "hot-reload")]

use astra::devtools::{HotReload, ReloadReport};
use astra::host::DeclarativeHost;
use astra::prelude::*;
use std::{
    fs,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};

#[path = "support/reload_child.rs"]
mod child;
#[path = "support/reload_forward.rs"]
mod forward;

#[component]
fn primary() -> impl View {
    text("Primary").size(120., 30.)
}

#[component]
fn secondary() -> impl View {
    text("Secondary").size(120., 30.)
}

#[component]
fn conditional(show_child: bool) -> impl View {
    let mut root = vstack(0.).push(secondary());
    if show_child {
        root = root.push(child::view());
    }
    root
}

fn render<V: View>(host: &mut DeclarativeHost, build: impl FnOnce() -> V) {
    host.render(
        Constraints {
            max_width: 300.,
            max_height: 200.,
        },
        build,
    );
}

struct Fixture {
    root: PathBuf,
    events: mpsc::Receiver<()>,
    _guard: HotReload,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("astra-surfaces-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("reload_surfaces.rs"),
            include_str!("reload_surfaces.rs"),
        )
        .unwrap();
        fs::write(
            root.join("reload_child.rs"),
            include_str!("support/reload_child.rs"),
        )
        .unwrap();
        fs::write(
            root.join("reload_forward.rs"),
            include_str!("support/reload_forward.rs"),
        )
        .unwrap();
        let checkout = root.clone();
        let (send, events) = mpsc::channel();
        let guard = HotReload::install_with_paths(
            move || {
                let _ = send.send(());
            },
            move |path| checkout.join(path.file_name().unwrap()),
        )
        .unwrap();
        Self {
            root,
            events,
            _guard: guard,
        }
    }

    fn initial(&self, files: usize) {
        for _ in 0..files {
            self.events.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        assert!(!HotReload::apply_report().changed());
    }

    fn next_update(&self) -> ReloadReport {
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            self.events
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .unwrap();
            let report = HotReload::apply_report();
            if report.changed() || !report.rejected.is_empty() {
                return report;
            }
        }
    }

    fn primary_text(&self, text: &str) {
        fs::write(
            self.root.join("reload_surfaces.rs"),
            include_str!("reload_surfaces.rs").replacen("\"Primary\"", &format!("{text:?}"), 1),
        )
        .unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn edits_target_all_instances_of_one_component_but_not_its_sibling() {
    // Hosts may be created before the UI event loop installs hot reload.
    let mut first = DeclarativeHost::default();
    let mut second = DeclarativeHost::default();
    let mut sibling = DeclarativeHost::default();
    let fixture = Fixture::new("owners");
    render(&mut first, primary);
    render(&mut second, primary);
    render(&mut sibling, secondary);
    fixture.initial(1);
    fixture.primary_text("Edited");
    let report = fixture.next_update();
    assert!(report.first_noticed_at.is_some());
    assert!(report.notification_to_apply.is_some());
    assert!(report.elapsed_since_notification().is_some());
    assert!(first.reload_affected(&report));
    assert!(second.reload_affected(&report));
    assert!(!sibling.reload_affected(&report));
    assert_eq!(report.affected_surfaces.len(), 2);
    let previous_surfaces = report.affected_surfaces.clone();
    render(&mut first, primary);
    assert!(first.display_list().commands.iter().any(|command|
        matches!(command, astra::render::DrawCommand::AlignedTextRun { text, .. } if text == "Edited")));

    drop(first);
    fixture.primary_text("Primary");
    let report = fixture.next_update();
    assert!(second.reload_affected(&report));
    assert!(!sibling.reload_affected(&report));
    assert_eq!(report.affected_surfaces.len(), 1);
    drop(second);
    fixture.primary_text("No current owner");
    let report = fixture.next_update();
    assert!(report.changed());
    assert!(report.affected_surfaces.is_empty());

    let mut replacement = DeclarativeHost::default();
    render(&mut replacement, primary);
    fixture.primary_text("New host");
    let report = fixture.next_update();
    assert!(replacement.reload_affected(&report));
    assert!(report
        .affected_surfaces
        .iter()
        .all(|id| !previous_surfaces.contains(id)));
}

#[test]
fn conditional_modules_resume_with_current_source_and_last_good_values() {
    let fixture = Fixture::new("conditional");
    let mut host = DeclarativeHost::default();
    render(&mut host, || conditional(true));
    fixture.initial(2);
    let child_path = fixture.root.join("reload_child.rs");
    fs::write(
        &child_path,
        include_str!("support/reload_child.rs").replace("\"Child\"", "\"Edited child\""),
    )
    .unwrap();
    assert!(host.reload_affected(&fixture.next_update()));
    render(&mut host, || conditional(false));
    fs::write(
        &child_path,
        include_str!("support/reload_child.rs").replace("\"Child\"", "\"While hidden\""),
    )
    .unwrap();
    render(&mut host, || conditional(true));
    let report = fixture.next_update();
    assert!(host.reload_affected(&report));
    render(&mut host, || conditional(true));
    assert!(host.display_list().commands.iter().any(|command|
        matches!(command, astra::render::DrawCommand::AlignedTextRun { text, .. } if text == "While hidden")));

    fs::write(&child_path, "{").unwrap();
    let rejected = fixture.next_update();
    assert!(!host.reload_affected(&rejected));
    assert!(!rejected.rejected.is_empty());
    // A hidden invalid module resumes from its cached last-good values.
    render(&mut host, || conditional(false));
    render(&mut host, || conditional(true));
    let rejected = fixture.next_update();
    assert!(!host.reload_affected(&rejected));
    assert!(host.display_list().commands.iter().any(|command|
        matches!(command, astra::render::DrawCommand::AlignedTextRun { text, .. } if text == "While hidden")));
}

#[test]
fn components_without_literal_slots_still_register_their_source() {
    let fixture = Fixture::new("forward");
    let mut host = DeclarativeHost::default();
    render(&mut host, forward::view);
    fixture.initial(2);
    fs::write(
        fixture.root.join("reload_forward.rs"),
        include_str!("support/reload_forward.rs").replace("super::primary()", "super::secondary()"),
    )
    .unwrap();
    let report = fixture.next_update();
    assert!(!host.reload_affected(&report));
    assert!(report.rejected[0].path.ends_with("reload_forward.rs"));
    let location = report.rejected[0]
        .location
        .as_ref()
        .expect("structural rejection should report a location");
    assert_eq!(location.symbol.as_deref(), Some("fn view"));
    assert_eq!(location.line, 4);
}

#[test]
fn headless_scene_builders_participate_in_surface_routing() {
    let fixture = Fixture::new("scene");
    let mut scene = astra::testing::TestScene::new(Constraints {
        max_width: 300.,
        max_height: 80.,
    });
    scene.render_with(primary);
    fixture.initial(1);
    fixture.primary_text("Preview edit");
    let report = fixture.next_update();
    assert!(scene.host.reload_affected(&report));
    assert_eq!(report.affected_surfaces.len(), 1);
    scene.render_with(primary);
}
