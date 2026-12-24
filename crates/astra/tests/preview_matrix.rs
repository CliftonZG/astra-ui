//! Headless preview-matrix tests: theme/locale/size cells on the shared scene.
//!
//! Each test renders a `View`-producing closure across a typed matrix on fresh
//! hosts and asserts layout, paint, direction, determinism, and zero-work
//! properties. RTL comes entirely from the existing i18n machinery.

use astra::host::DeclarativeHost;
use astra::prelude::*;
use astra::render::{DrawCommand, Rect};
use astra::resources::{tr, SharedCatalog};
use astra::testing::{PreviewCellsExt, PreviewEnv, PreviewMatrix, ThemeVariant};
use astra_platform::{Locale, StringCatalog};

/// Small en/fr/ar catalog mirroring `resource_env_rtl.rs`, kept local to scope the diff.
fn sample_catalog() -> SharedCatalog {
    let en = Locale::parse("en").unwrap();
    let ar = Locale::parse("ar").unwrap();
    let mut catalog = StringCatalog::new(en.clone());
    catalog.insert(en.clone(), "nav.title", "Inbox");
    catalog.insert(en, "action.send", "Send");
    catalog.insert(ar.clone(), "nav.title", "البريد الوارد");
    catalog.insert(ar, "action.send", "إرسال");
    SharedCatalog::new(catalog)
}

/// Collect `(text, align, rect)` for every aligned text run in a display list.
fn aligned_texts(dl: &astra::render::DisplayList) -> Vec<(String, TextAlign, Rect)> {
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

/// Count all aligned text runs (one per wrapped line) in a display list.
fn aligned_run_count(dl: &astra::render::DisplayList) -> usize {
    dl.commands
        .iter()
        .filter(|cmd| matches!(cmd, DrawCommand::AlignedTextRun { .. }))
        .count()
}

/// Theme-driven fill colors differ (light surface is lighter than dark surface).
fn fill_colors(dl: &astra::render::DisplayList) -> Vec<[f32; 4]> {
    dl.commands
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCommand::FillRect { color, .. } | DrawCommand::RoundedRect { color, .. } => {
                Some([color.r, color.g, color.b, color.a])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn theme_matrix_same_layout_differing_paint() {
    let view = || {
        vstack(8.)
            .push(button("Save").on_click_id("save").size(120., 32.))
            .push(text("Body").size(120., 24.))
            .size(200., 120.)
    };
    let cells = PreviewMatrix::new([
        PreviewEnv::dark().size(200., 120.),
        PreviewEnv::light().size(200., 120.),
    ])
    .render(view);
    assert_eq!(cells.len(), 2);

    // Identical layout geometry: every hit-target rect matches pairwise.
    let dark = &cells[0].snapshot;
    let light = &cells[1].snapshot;
    assert_eq!(dark.hit_targets.len(), light.hit_targets.len());
    for (a, b) in dark.hit_targets.iter().zip(light.hit_targets.iter()) {
        assert_eq!(a.id, b.id);
        assert!(
            (a.rect.x - b.rect.x).abs() < 1e-3,
            "{:?} vs {:?}",
            a.rect,
            b.rect
        );
        assert!((a.rect.y - b.rect.y).abs() < 1e-3);
        assert!((a.rect.width - b.rect.width).abs() < 1e-3);
        assert!((a.rect.height - b.rect.height).abs() < 1e-3);
    }

    // Differing theme-driven paint: the set of fill colors is not identical.
    assert_ne!(
        fill_colors(&dark.display_list),
        fill_colors(&light.display_list),
        "dark and light themes must emit different fills"
    );
}

#[test]
fn rtl_cell_mirrors_ltr_geometry() {
    let catalog = sample_catalog();
    let view = || {
        hstack(8.)
            .push(tr("nav.title", "Fallback").size(120., 28.))
            .push(
                button("Send")
                    .resource_key("action.send")
                    .on_click_id("send"),
            )
            .size(360., 48.)
    };
    let cells = PreviewMatrix::new([
        PreviewEnv::dark()
            .with_locale(Locale::parse("en-US").unwrap())
            .size(360., 120.),
        PreviewEnv::dark()
            .with_locale(Locale::parse("ar-SA").unwrap())
            .size(360., 120.),
    ])
    .with_catalog(catalog)
    .render(view);

    let en = &cells[0].snapshot;
    let ar = &cells[1].snapshot;

    // LTR cell: English title is start-aligned.
    assert!(aligned_texts(&en.display_list)
        .iter()
        .any(|(t, align, _)| t == "Inbox" && *align == TextAlign::Start));
    // RTL cell (driven purely by ar-SA locale): Arabic title flips to end-aligned.
    assert!(aligned_texts(&ar.display_list)
        .iter()
        .any(|(t, align, _)| t == "البريد الوارد" && *align == TextAlign::End));

    // Mirrored geometry: the leading element's x differs between LTR and RTL.
    let en_title = aligned_texts(&en.display_list)
        .into_iter()
        .find(|(t, _, _)| t == "Inbox")
        .unwrap()
        .2;
    let ar_title = aligned_texts(&ar.display_list)
        .into_iter()
        .find(|(t, _, _)| t == "البريد الوارد")
        .unwrap()
        .2;
    assert!(
        (en_title.x - ar_title.x).abs() > 1.0,
        "RTL must mirror the leading element: en {en_title:?} vs ar {ar_title:?}"
    );
}

#[test]
fn compact_vs_wide_wrapping() {
    let paragraph = "The quick brown fox jumps over the lazy dog near the riverbank at dawn.";
    let view = move || text(paragraph).wrap(true).fill_width().height(200.);
    let cells = PreviewMatrix::new([
        PreviewEnv::dark().size(160., 200.),
        PreviewEnv::dark().size(640., 200.),
    ])
    .render(view);

    let compact_lines = aligned_run_count(&cells[0].snapshot.display_list);
    let wide_lines = aligned_run_count(&cells[1].snapshot.display_list);
    assert!(
        compact_lines > wide_lines,
        "compact ({compact_lines}) must wrap to more lines than wide ({wide_lines})"
    );
}

#[test]
fn cross_cell_label_assertion_passes() {
    let catalog = sample_catalog();
    let view = || tr("nav.title", "Fallback").size(160., 28.);
    let cells = PreviewMatrix::cartesian(
        &[ThemeVariant::Dark, ThemeVariant::Light],
        &[Locale::parse("en-US").unwrap()],
        &[(200.0, 80.0)],
    )
    .with_catalog(catalog)
    .render(view);
    assert_eq!(cells.len(), 2);
    cells.assert_label_in_every_cell("Inbox");
    cells.assert_every("has a title node", |c| !c.snapshot.semantics.is_empty());
}

#[test]
#[should_panic(expected = "clips text")]
fn cross_cell_clip_assertion_fails() {
    // Text far wider than the tiny viewport, fixed size so it cannot shrink.
    let view = || {
        text("A very long title that cannot possibly fit")
            .wrap(false)
            .size(600., 24.)
    };
    let cells = PreviewMatrix::new([PreviewEnv::dark().size(100., 40.)]).render(view);
    cells.assert_no_text_clipped();
}

#[test]
fn deterministic_order() {
    let cells = PreviewMatrix::cartesian(
        &[ThemeVariant::Dark, ThemeVariant::Light],
        &[
            Locale::parse("en-US").unwrap(),
            Locale::parse("ar-SA").unwrap(),
        ],
        &[(320.0, 240.0), (640.0, 240.0)],
    )
    .render(|| text("x").size(40., 20.));

    let labels: Vec<String> = cells.iter().map(|c| c.env.label()).collect();
    assert_eq!(
        labels,
        vec![
            "dark/en-US/320x240",
            "dark/en-US/640x240",
            "dark/ar-SA/320x240",
            "dark/ar-SA/640x240",
            "light/en-US/320x240",
            "light/en-US/640x240",
            "light/ar-SA/320x240",
            "light/ar-SA/640x240",
        ]
    );
}

#[test]
fn zero_work_on_repeat_same_env() {
    // Single-host path: applying one env and rendering the identical view twice
    // does zero layout and paint work on the second frame.
    let bounds = Constraints {
        max_width: 320.,
        max_height: 120.,
    };
    let view = || {
        vstack(8.)
            .push(text("Title").size(120., 28.))
            .push(button("Go").on_click_id("go").size(80., 32.))
            .size(200., 120.)
    };
    let mut host = DeclarativeHost::default();
    host.set_locale(Locale::parse("en-US").unwrap());
    host.reconcile(view(), bounds);
    let second = host.reconcile(view(), bounds);
    assert_eq!(second.layouts_recomputed, 0);
    assert_eq!(second.nodes_repainted, 0);
}
