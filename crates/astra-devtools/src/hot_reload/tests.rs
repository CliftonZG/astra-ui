use super::*;
use std::{fs, sync::mpsc, time::Duration};

const SOURCE: &str = "#[component] fn build() { let gap = 4.0; }";

#[test]
fn same_named_components_in_two_modules_have_independent_errors_and_values() {
    let root = std::env::temp_dir().join(format!("astra-report-modules-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    for name in ["first.rs", "second.rs"] {
        fs::write(root.join(name), SOURCE).unwrap();
    }
    let checkout = root.clone();
    let (send, receive) = mpsc::channel();
    let guard = HotReload::install_with_paths(
        move || {
            let _ = send.send(());
        },
        move |path| checkout.join(path),
    )
    .unwrap();
    HotReload::component("first.rs", SOURCE);
    HotReload::component("second.rs", SOURCE);
    let wake = || receive.recv_timeout(Duration::from_secs(3)).unwrap();
    wake();
    wake();
    assert!(!HotReload::apply_report().changed());

    fs::write(root.join("first.rs"), SOURCE.replace("4.0", "6.0")).unwrap();
    fs::write(root.join("second.rs"), "fn {").unwrap();
    wake();
    wake();
    let report = HotReload::apply_report();
    assert_eq!(report.updated[0].path, Path::new("first.rs"));
    assert_eq!(report.updated[0].components, ["build"]);
    assert_eq!(report.rejected[0].path, Path::new("second.rs"));
    assert!(matches!(
        report.rejected[0].issue,
        ReloadIssue::InvalidSource(_)
    ));
    assert_eq!(
        HotReload::component("first.rs", SOURCE)
            .slots("build")
            .number(0, 4.),
        6.
    );
    assert_eq!(
        HotReload::component("second.rs", SOURCE)
            .slots("build")
            .number(0, 4.),
        4.
    );

    fs::remove_file(root.join("first.rs")).unwrap();
    wake();
    let report = HotReload::apply_report();
    assert!(matches!(
        report.rejected[0].issue,
        ReloadIssue::Unavailable(_)
    ));
    assert_eq!(
        HotReload::component("first.rs", SOURCE)
            .slots("build")
            .number(0, 4.),
        6.
    );
    fs::write(root.join("first.rs"), SOURCE).unwrap();
    wake();
    let report = HotReload::apply_report();
    assert_eq!(report.updated[0].components, ["build"]);
    assert_eq!(
        HotReload::component("first.rs", SOURCE)
            .slots("build")
            .number(0, 4.),
        4.
    );
    drop(guard);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn registration_failures_wake_and_report_instead_of_silently_disabling_reload() {
    let missing = std::env::temp_dir()
        .join(format!("astra-unavailable-parent-{}", std::process::id()))
        .join("source.rs");
    let (send, receive) = mpsc::channel();
    let guard = HotReload::install_with_paths(
        move || {
            let _ = send.send(());
        },
        move |_| missing.clone(),
    )
    .unwrap();
    HotReload::component("missing.rs", SOURCE);
    receive.recv_timeout(Duration::from_secs(3)).unwrap();
    let report = HotReload::apply_report();
    assert!(!report.changed());
    assert_eq!(report.rejected[0].path, Path::new("missing.rs"));
    assert!(matches!(
        report.rejected[0].issue,
        ReloadIssue::Unavailable(_)
    ));
    assert!(HotReload::apply_report().rejected.is_empty());
    drop(guard);
}
