#![cfg(feature = "hot-reload")]

use astra::host::DeclarativeHost;
use astra::platform::{Locale, ResourceKey, StringCatalog};
use astra::prelude::*;
use astra::resources::{tr, SharedCatalog};
use std::{fs, sync::mpsc, time::Duration};

#[component(live = host.live)]
fn heading(host: &DeclarativeHost, catalog: &StringCatalog, locale: &Locale) -> (f32, String) {
    let spacing = 8.0;
    let fallback = "Inbox";
    let key = ResourceKey::new("mail.inbox");
    (
        spacing,
        catalog.lookup(locale, &key).unwrap_or(fallback).to_owned(),
    )
}

#[component(live = host.live)]
fn footer(host: &DeclarativeHost) -> f32 {
    let spacing = 8.0;
    spacing
}

#[test]
fn reloading_one_component_preserves_catalog_keys_and_other_components() {
    let source = include_str!("live_i18n.rs");
    let path = std::env::temp_dir().join(format!("astra-i18n-{}.rs", std::process::id()));
    let edited = source
        .replacen("8.0", "12.0", 1)
        .replacen("Inbox", "Mail", 1);
    fs::write(&path, &edited).unwrap();
    let (send, receive) = mpsc::channel();
    let mut host = DeclarativeHost::default();
    host.watch_source(path.clone(), source, move || send.send(()).unwrap())
        .unwrap();
    receive.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(host.apply_reload().unwrap());

    let en = Locale::parse("en").unwrap();
    let fr = Locale::parse("fr").unwrap();
    let mut catalog = StringCatalog::new(en.clone());
    catalog.insert(fr.clone(), "mail.inbox", "Réception");
    assert_eq!(heading(&host, &catalog, &fr), (12., "Réception".into()));
    assert_eq!(heading(&host, &catalog, &en), (12., "Mail".into()));
    assert_eq!(footer(&host), 8.);

    fs::write(&path, edited.replacen("mail.inbox", "mail.outbox", 1)).unwrap();
    receive.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(host.apply_reload().is_err());
    assert_eq!(heading(&host, &catalog, &fr), (12., "Réception".into()));

    // Host ResourceEnv resolves stable ResourceKey independently of literal hot reload.
    host.set_catalog(SharedCatalog::new(catalog));
    host.set_locale(fr);
    let bounds = Constraints {
        max_width: 240.,
        max_height: 40.,
    };
    host.mount(tr("mail.inbox", "Inbox").size(200., 30.), bounds);
    assert!(host
        .semantics
        .iter()
        .any(|(_, node)| node.label == "Réception"));

    drop(host);
    fs::remove_file(path).unwrap();
}
