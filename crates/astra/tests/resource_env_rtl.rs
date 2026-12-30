use astra::host::DeclarativeHost;
use astra::prelude::*;
use astra::render::DrawCommand;
use astra::resources::{tr, tr_args, SharedCatalog};
use astra::testing::TestScene;
use astra::text_input::TextInputEvent;
use astra_platform::{
    LayoutDirection, Locale, PluralCategory, PluralForms, ResourceKey, StringCatalog,
};
use astra_widgets::ScrollPhase;

fn sample_catalog() -> SharedCatalog {
    let en = Locale::parse("en").unwrap();
    let fr = Locale::parse("fr").unwrap();
    let ar = Locale::parse("ar").unwrap();
    let mut catalog = StringCatalog::new(en.clone());
    catalog.insert(en.clone(), "nav.title", "Inbox");
    catalog.insert(en.clone(), "nav.count", "{count} messages");
    catalog.insert(en.clone(), "field.search", "Search messages");
    catalog.insert(en.clone(), "action.send", "Send");
    catalog.insert(en.clone(), "opt.compact", "Compact");
    catalog.insert(en, "only.default", "Default fallback");

    catalog.insert(fr.clone(), "nav.title", "Boîte de réception");
    catalog.insert(fr.clone(), "nav.count", "{count} messages reçus");
    catalog.insert(fr.clone(), "field.search", "Rechercher");
    catalog.insert(fr.clone(), "action.send", "Envoyer");
    catalog.insert(fr, "opt.compact", "Compacte");

    catalog.insert(ar.clone(), "nav.title", "البريد الوارد");
    catalog.insert(ar.clone(), "nav.count", "{count} رسائل");
    catalog.insert(ar.clone(), "field.search", "بحث");
    catalog.insert(ar.clone(), "action.send", "إرسال");
    catalog.insert(ar, "opt.compact", "مضغوط");
    SharedCatalog::new(catalog)
}

fn aligned_texts(dl: &astra::render::DisplayList) -> Vec<(String, TextAlign, astra::render::Rect)> {
    dl.commands
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCommand::AlignedTextRun {
                text, align, rect, ..
            } => Some((text.clone(), *align, *rect)),
            _ => None,
        })
        .collect()
}

#[test]
fn two_hosts_isolate_locale_and_direction_and_skip_unrelated_catalog_edits() {
    let catalog = sample_catalog();
    let bounds = Constraints {
        max_width: 360.,
        max_height: 120.,
    };
    let build = || {
        hstack(8.)
            // Leave room for the full translated title even with wider system fonts.
            .push(tr("nav.title", "Fallback").size(200., 28.))
            .push(
                button("Send")
                    .resource_key("action.send")
                    .on_click_id("send"),
            )
            .size(360., 48.)
    };

    let mut english = TestScene::new(bounds);
    english.host.set_catalog(catalog.clone());
    english.host.set_locale(Locale::parse("en-US").unwrap());

    let mut arabic = TestScene::new(bounds);
    arabic.host.set_catalog(catalog.clone());
    arabic.host.set_locale(Locale::parse("ar-SA").unwrap());

    let en_frame = english.render(build());
    let ar_frame = arabic.render(build());
    assert!(!english.host.is_rtl());
    assert!(arabic.host.is_rtl());

    assert!(aligned_texts(&en_frame.display_list)
        .iter()
        .any(|(t, align, _)| t == "Inbox" && *align == TextAlign::Start));
    assert!(aligned_texts(&ar_frame.display_list)
        .iter()
        .any(|(t, align, _)| t == "البريد الوارد" && *align == TextAlign::End));
    assert!(en_frame.semantics.iter().any(|s| s.label == "Inbox"));
    assert!(ar_frame
        .semantics
        .iter()
        .any(|s| s.label == "البريد الوارد"));

    // Unchanged repeated frame does zero layout and zero paint work.
    let idle = english.render(build());
    assert_eq!(idle.profile.layouts_recomputed, 0);
    assert_eq!(idle.profile.nodes_repainted, 0);

    // Mutating Host B's locale leaves Host A untouched.
    arabic.host.set_locale(Locale::parse("fr-CA").unwrap());
    let fr_frame = arabic.render(build());
    assert!(!arabic.host.is_rtl());
    assert!(aligned_texts(&fr_frame.display_list)
        .iter()
        .any(|(t, _, _)| t == "Boîte de réception"));
    let en_again = english.render(build());
    assert_eq!(en_again.profile.layouts_recomputed, 0);
    assert_eq!(en_again.profile.nodes_repainted, 0);

    // Updating a French catalog entry repaints only the French host, not English.
    catalog.update(|c| {
        c.insert(Locale::parse("fr").unwrap(), "nav.title", "Réception");
    });
    let en_after = english.host.refresh(bounds).unwrap();
    assert_eq!(en_after.layouts_recomputed, 0);
    assert_eq!(en_after.nodes_repainted, 0);

    let fr_after = arabic.host.refresh(bounds).unwrap();
    assert!(fr_after.layouts_recomputed > 0);
    assert!(fr_after.nodes_repainted > 0);
    assert!(aligned_texts(arabic.host.display_list())
        .iter()
        .any(|(t, _, _)| t == "Réception"));
    assert!(arabic
        .host
        .semantics
        .iter()
        .any(|(_, s)| s.label == "Réception"));
}

#[test]
fn locale_switch_en_fr_ar_preserves_keyed_draft_focus_selection_undo_ime_and_scroll() {
    let catalog = sample_catalog();
    let bounds = Constraints {
        max_width: 420.,
        max_height: 220.,
    };
    let build = || {
        let scroll_content = vstack(4.)
            .push(tr("nav.title", "Inbox").size(300., 100.))
            .push(tr("action.send", "Send").size(300., 100.));

        vstack(8.)
            .push(tr_args("nav.count", "{count} items", [("count", "3")]).key("count"))
            .push(tr("only.default", "Missing").key("fallback"))
            .push(
                text_field("Search")
                    .resource_key("field.search")
                    .field_id("search")
                    .key("search-field")
                    .size(320., 36.),
            )
            .push(
                scroll_view(320., 60., 220.)
                    .push(scroll_content)
                    .scroll_id("results")
                    .key("results-scroll"),
            )
            .size(420., 220.)
    };

    let mut scene = TestScene::new(bounds);
    scene.host.set_catalog(catalog);
    scene.host.set_locale(Locale::parse("en").unwrap());
    scene.render(build());

    assert!(scene.host.focus_field("search"));
    let focused_id = scene.host.hit_targets.focused_id().unwrap();
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("hello ".into())));
    scene.dispatch(UiEvent::Text(TextInputEvent::Insert("world".into())));
    scene.dispatch(UiEvent::Text(TextInputEvent::MoveWordLeft { extend: true }));
    scene.dispatch(UiEvent::Text(TextInputEvent::ImePreedit(Some("わ".into()))));
    assert!(scene
        .host
        .handle_scroll(50., 150., 0., 44., ScrollPhase::Moved));

    for (tag, expected_count, expected_rtl) in [
        ("fr", "3 messages reçus", false),
        ("ar", "3 رسائل", true),
        ("en", "3 messages", false),
    ] {
        scene.host.set_locale(Locale::parse(tag).unwrap());
        let frame = scene.render(build());
        assert_eq!(scene.host.is_rtl(), expected_rtl);
        assert!(!frame.reconcile.remounted);
        assert_eq!(frame.focused, Some(focused_id));
        assert_eq!(scene.host.field_value("search"), Some("hello world"));
        let state = scene.host.text_states.get(&focused_id).unwrap();
        assert_eq!(state.selected_text(), Some("world"));
        assert_eq!(state.ime_preedit.as_deref(), Some("わ"));
        assert_eq!(scene.host.scroll_state("results").unwrap().offset_y, 44.);
        assert!(frame.semantics.iter().any(|s| s.label == expected_count));
        assert!(frame
            .semantics
            .iter()
            .any(|s| s.label == "Default fallback"));
    }

    // Undo history survived every locale and direction transition.
    scene.dispatch(UiEvent::Text(TextInputEvent::ImePreedit(None)));
    scene.dispatch(UiEvent::Text(TextInputEvent::Undo));
    assert_eq!(scene.host.field_value("search"), Some("hello "));

    // Plural formatting resolves CLDR rules against the host's primary locale.
    let forms = PluralForms::new()
        .with(PluralCategory::Zero, "لا ملفات")
        .with(PluralCategory::One, "ملف واحد")
        .with(PluralCategory::Two, "ملفان")
        .with(PluralCategory::Few, "{count} ملفات")
        .with(PluralCategory::Other, "{count} ملف");
    scene.host.set_locale(Locale::parse("ar").unwrap());
    assert_eq!(
        scene.host.resource_env.resolve_plural(&forms, 2).as_deref(),
        Some("ملفان")
    );
}

#[test]
fn retained_rtl_toggle_matches_fresh_mount_and_respects_explicit_ltr_code_pane() {
    let bounds = Constraints {
        max_width: 400.,
        max_height: 200.,
    };
    let build = || {
        let code_pane = hstack(6.)
            .push(text("fn main()").size(70., 20.).on_click_id("code-a"))
            .push(text("{}").size(30., 20.).on_click_id("code-b"));

        vstack(8.)
            .push(
                hstack(10.)
                    .push(button("First").size(80., 30.).on_click_id("first"))
                    .push(button("Second").size(100., 30.).on_click_id("second"))
                    .size(374., 30.),
            )
            .push(code_pane.ltr().size(200., 24.))
            .push(
                hstack(8.)
                    .push(
                        text("logical")
                            .text_align(TextAlignMode::Start)
                            .size(90., 20.),
                    )
                    .push(
                        text("physical-left")
                            .text_align(TextAlignMode::Left)
                            .size(90., 20.),
                    )
                    .size(374., 24.),
            )
            .pad_logical(20., 8., 6., 8.)
            .size(400., 200.)
    };

    // Retained host starts LTR then toggles to RTL.
    let mut retained = DeclarativeHost::default();
    retained.mount(build(), bounds);
    let ltr_first = retained.hit_targets.target_by_action("first").unwrap().rect;
    let ltr_second = retained
        .hit_targets
        .target_by_action("second")
        .unwrap()
        .rect;
    assert!(ltr_first.x < ltr_second.x);
    assert_eq!(ltr_first.x, 20.0);

    retained.set_layout_direction(Some(LayoutDirection::Rtl));
    retained.reconcile(build(), bounds);

    // Fresh host mounts directly in RTL.
    let mut fresh = DeclarativeHost::default();
    fresh.set_layout_direction(Some(LayoutDirection::Rtl));
    fresh.mount(build(), bounds);

    assert_eq!(retained.hit_targets.targets(), fresh.hit_targets.targets());

    let rtl_first = retained.hit_targets.target_by_action("first").unwrap().rect;
    let rtl_second = retained
        .hit_targets
        .target_by_action("second")
        .unwrap()
        .rect;
    // Logical padding (start=20, end=6) swaps in RTL: left=6, right=20.
    // Inside width 374 starting at x=6, First (w=80) sits at the right edge: 6 + 374 - 80 = 300.
    assert!((rtl_first.x - 300.0).abs() < 0.1, "got {rtl_first:?}");
    assert!((rtl_second.x - 190.0).abs() < 0.1, "got {rtl_second:?}");
    assert!(rtl_first.x > rtl_second.x);

    // Clicking the RTL-mirrored coordinates hits the right action.
    assert_eq!(
        retained.pointer_click(rtl_first.x + 10., rtl_first.y + 10.),
        Some("first".into())
    );
    assert_eq!(
        retained.pointer_click(rtl_second.x + 10., rtl_second.y + 10.),
        Some("second".into())
    );

    // Explicit `.ltr()` code pane keeps LTR child ordering inside an RTL host.
    let code_a = retained
        .hit_targets
        .target_by_action("code-a")
        .unwrap()
        .rect;
    let code_b = retained
        .hit_targets
        .target_by_action("code-b")
        .unwrap()
        .rect;
    assert!(
        code_a.x < code_b.x,
        "code pane must remain LTR: {code_a:?} vs {code_b:?}"
    );

    // Logical "start" flips to TextAlign::End in RTL, while physical "left" stays Start.
    let texts = aligned_texts(retained.display_list());
    assert!(texts
        .iter()
        .any(|(t, align, _)| t == "logical" && *align == TextAlign::End));
    assert!(texts
        .iter()
        .any(|(t, align, _)| t == "physical-left" && *align == TextAlign::Start));

    // Toggle back to LTR and verify parity with a fresh LTR mount.
    retained.set_layout_direction(Some(LayoutDirection::Ltr));
    retained.reconcile(build(), bounds);
    let mut fresh_ltr = DeclarativeHost::default();
    fresh_ltr.mount(build(), bounds);
    assert_eq!(
        retained.hit_targets.targets(),
        fresh_ltr.hit_targets.targets()
    );
}

#[test]
fn placeholder_validation_detects_missing_and_extra_tokens() {
    let en = Locale::parse("en").unwrap();
    let fr = Locale::parse("fr").unwrap();
    let mut catalog = StringCatalog::new(en.clone());
    catalog.insert(en, "files.count", "{user} opened {count} files");
    catalog.insert(
        fr.clone(),
        "files.count",
        "{user} a ouvert {total} fichiers",
    );
    let mismatches = catalog.validate_placeholders();
    assert_eq!(mismatches.len(), 1);
    assert_eq!(mismatches[0].locale, fr);
    assert_eq!(mismatches[0].key, ResourceKey::new("files.count"));
    assert_eq!(mismatches[0].missing, vec!["count"]);
    assert_eq!(mismatches[0].extra, vec!["total"]);
}

#[cfg(feature = "hot-reload")]
#[test]
fn json_catalog_watcher_reloads_valid_saves_and_keeps_last_good_on_invalid_json() {
    use std::{fs, sync::mpsc, time::Duration};

    let dir = std::env::temp_dir().join(format!("astra-catalog-watch-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fr.json");
    fs::write(&path, r#"{"nav.title":"Boîte"}"#).unwrap();

    let catalog = SharedCatalog::empty(Locale::parse("en").unwrap());
    let (tx, rx) = mpsc::channel();
    let mut host = DeclarativeHost::default();
    host.set_catalog(catalog);
    host.set_locale(Locale::parse("fr").unwrap());
    host.watch_json_locale(Locale::parse("fr").unwrap(), &path, move || {
        let _ = tx.send(());
    })
    .unwrap();

    let bounds = Constraints {
        max_width: 240.,
        max_height: 60.,
    };
    host.mount(tr("nav.title", "Inbox").size(200., 30.), bounds);

    // Initial watcher read.
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(host.poll_catalog_watchers());
    assert!(host.catalog_watch_errors().is_empty());
    host.refresh(bounds);
    assert!(aligned_texts(host.display_list())
        .iter()
        .any(|(t, _, _)| t == "Boîte"));

    // Valid edit updates rendered text and semantics.
    fs::write(&path, r#"{"nav.title":"Réception"}"#).unwrap();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(host.poll_catalog_watchers());
    host.refresh(bounds);
    assert!(aligned_texts(host.display_list())
        .iter()
        .any(|(t, _, _)| t == "Réception"));

    // Malformed JSON keeps previous catalog and surfaces diagnostic error.
    fs::write(&path, "{broken").unwrap();
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(!host.poll_catalog_watchers());
    assert_eq!(host.catalog_watch_errors().len(), 1);
    host.refresh(bounds);
    assert!(aligned_texts(host.display_list())
        .iter()
        .any(|(t, _, _)| t == "Réception"));

    drop(host);
    fs::remove_dir_all(dir).unwrap();
}
