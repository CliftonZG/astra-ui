#![cfg(feature = "hot-reload")]

use astra::devtools::HotReload;
use astra::prelude::*;
use std::{fs, sync::mpsc, time::Duration};

#[component]
fn spacing() -> f32 {
    let gap = 4.0;
    gap * 2.0
}

#[test]
fn registration_is_lazy_and_scoped_to_the_ui_thread() {
    let path = std::env::temp_dir().join(format!("astra-auto-{}.rs", std::process::id()));
    let edited = include_str!("automatic_reload.rs").replacen("4.0", "6.0", 1);
    fs::write(&path, edited).unwrap();
    let (send, receive) = mpsc::channel();
    let source = path.clone();
    let guard = HotReload::install_with_paths(
        move || {
            let _ = send.send(());
        },
        move |compiled| {
            assert!(compiled.ends_with("tests/automatic_reload.rs"));
            source.clone()
        },
    )
    .unwrap();
    assert!(HotReload::install(|| {}).is_err());
    assert!(receive.try_recv().is_err());
    assert_eq!(spacing(), 8.);
    receive.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(HotReload::apply());
    assert_eq!(spacing(), 12.);
    assert_eq!(std::thread::spawn(spacing).join().unwrap(), 8.);
    drop(guard);
    assert_eq!(spacing(), 8.);
    assert!(!HotReload::apply());
    fs::remove_file(path).unwrap();
}

#[test]
fn reload_report_identifies_changes_reverts_and_rejected_saves() {
    use astra::devtools::ReloadIssue;
    let compiled = include_str!("automatic_reload.rs");
    let path = std::env::temp_dir().join(format!("astra-report-{}.rs", std::process::id()));
    fs::write(&path, compiled).unwrap();
    let (send, receive) = mpsc::channel();
    let source = path.clone();
    let guard = HotReload::install_with_paths(
        move || {
            let _ = send.send(());
        },
        move |_| source.clone(),
    )
    .unwrap();
    assert_eq!(spacing(), 8.);
    let apply = || {
        receive.recv_timeout(Duration::from_secs(3)).unwrap();
        HotReload::apply_report()
    };
    assert!(!apply().changed());
    fs::write(&path, compiled.replacen("4.0", "6.0", 1)).unwrap();
    let report = apply();
    assert!(report.changed());
    assert_eq!(report.updated.len(), 1);
    assert!(report.updated[0]
        .path
        .ends_with("tests/automatic_reload.rs"));
    assert_eq!(report.updated[0].components, ["spacing"]);
    assert_eq!(spacing(), 12.);

    fs::write(&path, "fn {").unwrap();
    let report = apply();
    assert!(!report.changed());
    assert!(matches!(
        report.rejected[0].issue,
        ReloadIssue::InvalidSource(_)
    ));
    assert_eq!(spacing(), 12.);

    fs::write(&path, compiled.replacen("gap * 2.0", "gap + 2.0", 1)).unwrap();
    let report = apply();
    assert!(!report.changed());
    assert_eq!(report.rejected[0].issue, ReloadIssue::RebuildRequired);
    let location = report.rejected[0]
        .location
        .as_ref()
        .expect("rebuild rejection should identify the edited function");
    assert_eq!(location.symbol.as_deref(), Some("fn spacing"));
    assert_eq!(
        compiled.lines().nth(location.line - 1),
        Some("fn spacing() -> f32 {")
    );
    assert_eq!(spacing(), 12.);

    // A revert removes all override slots, but must still invalidate spacing.
    fs::write(&path, compiled).unwrap();
    let report = apply();
    assert!(report.changed());
    assert_eq!(report.updated[0].components, ["spacing"]);
    assert_eq!(spacing(), 8.);
    assert!(!HotReload::apply_report().changed());
    drop(guard);
    fs::remove_file(path).unwrap();
}
