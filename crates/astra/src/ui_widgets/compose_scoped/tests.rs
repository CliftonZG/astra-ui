use super::*;
use astra_style_layout::Constraints;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: 640.0,
    }
}

#[test]
fn composition_local_nested_scoping_restores_previous_values() {
    let local_spacing = CompositionLocal::new(8.0_f32);
    let local_tag = CompositionLocal::new("root".to_string());

    assert_eq!(local_spacing.current(), 8.0);
    assert_eq!(local_spacing.try_current(), None);
    assert_eq!(local_spacing.depth(), 0);
    assert_eq!(local_tag.current(), "root");

    let result = local_spacing.provide(16.0, || {
        assert_eq!(local_spacing.current(), 16.0);
        assert_eq!(local_spacing.try_current(), Some(16.0));
        assert_eq!(local_spacing.depth(), 1);
        assert_eq!(local_tag.current(), "root");

        local_tag.provide("inner".to_string(), || {
            local_spacing.provide(24.0, || {
                assert_eq!(local_spacing.current(), 24.0);
                assert_eq!(local_spacing.depth(), 2);
                assert_eq!(local_tag.current(), "inner");
                42
            })
        })
    });

    assert_eq!(result, 42);
    assert_eq!(local_spacing.current(), 8.0);
    assert_eq!(local_spacing.depth(), 0);
    assert_eq!(local_tag.current(), "root");
    assert_eq!(local_tag.depth(), 0);
}

#[test]
fn composition_local_panic_safety_pops_stack_on_unwind() {
    let local_val = CompositionLocal::new(10_i32);

    local_val.provide(20, || {
        assert_eq!(local_val.current(), 20);
        assert_eq!(local_val.depth(), 1);

        let panicked = catch_unwind(AssertUnwindSafe(|| {
            local_val.provide(99, || {
                assert_eq!(local_val.current(), 99);
                assert_eq!(local_val.depth(), 2);
                panic!("simulated builder panic");
            });
        }));
        assert!(panicked.is_err());

        // RAII PopGuard must have popped 99 and restored 20.
        assert_eq!(local_val.current(), 20);
        assert_eq!(local_val.depth(), 1);
    });

    assert_eq!(local_val.current(), 10);
    assert_eq!(local_val.depth(), 0);
}

#[test]
fn surface_propagates_local_content_color_to_themed_text() {
    let theme = ThemeTokens::dark();
    let custom_accent = Color::rgba(0.95, 0.45, 0.20, 1.0);
    let default_before = local_content_color();

    let view = surface(
        &theme,
        SurfaceConfig::new().content_color(custom_accent),
        || {
            assert_eq!(local_content_color(), custom_accent);
            themed_text("Inherited accent label")
        },
    );

    // Scope must be restored after `surface(...)` returns.
    assert_eq!(local_content_color(), default_before);

    let mut next_id = 1;
    let node = view.into_node(&mut next_id);
    assert_eq!(node.modifiers.foreground, Some(custom_accent.to_array()));
    assert_eq!(node.children.len(), 1);
    assert_eq!(
        node.children[0].modifiers.foreground,
        Some(custom_accent.to_array())
    );
}

#[test]
fn tonal_elevation_shifts_surface_color_toward_tint() {
    let theme = ThemeTokens::dark();
    let base = theme.surface;
    let tint = theme.accent;

    // Non-positive and non-finite elevations leave color untouched.
    assert_eq!(tonal_elevation_color(base, tint, 0.0), base);
    assert_eq!(tonal_elevation_color(base, tint, -4.0), base);
    assert_eq!(tonal_elevation_color(base, tint, f32::NAN), base);

    let elev_1 = tonal_elevation_color(base, tint, 1.0);
    let elev_6 = tonal_elevation_color(base, tint, 6.0);
    let elev_12 = tonal_elevation_color(base, tint, 12.0);

    // Blue channel of `theme.accent` (0.91) is higher than `theme.surface` (0.18),
    // so higher tonal elevation must monotonically shift blue toward tint.
    assert!(elev_1.b > base.b);
    assert!(elev_6.b > elev_1.b);
    assert!(elev_12.b > elev_6.b);
    assert_eq!(elev_12.a, base.a);

    // Verify `surface(...)` applies the tonal elevation color to its background.
    let elevated_view = surface(
        &theme,
        SurfaceConfig::new().tonal_elevation(6.0),
        || themed_text("Elevated card"),
    );
    let mut next_id = 1;
    let node = elevated_view.into_node(&mut next_id);
    assert_eq!(node.modifiers.background, Some(elev_6.to_array()));
}

#[test]
fn surface_config_builders_and_mount_render() {
    let theme = ThemeTokens::dark();
    let border_col = theme.accent;
    let cfg = SurfaceConfig::new()
        .tonal_elevation(3.0)
        .corner_radius(theme.radius_md())
        .border(1.5, border_col)
        .shadow_blur(12.0)
        .clip(true);

    let view = surface(&theme, cfg, || {
        col![6.0;
            themed_text("Surface Header").bold(),
            themed_text("Body copy inheriting content color"),
        ]
    });

    let mut next_id = 1;
    let node = view.into_node(&mut next_id);
    assert_eq!(node.modifiers.corner_radius, Some(theme.radius_md()));
    assert_eq!(node.modifiers.border, Some((1.5, border_col.to_array())));
    assert!(node.modifiers.shadow.is_some());
    assert_eq!(node.modifiers.shadow.unwrap().blur, 12.0);
    assert!(node.modifiers.clip);

    // Verify full mount & display list generation in AstraApp.
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(node, viewport());
    assert!(!app.display_list().commands.is_empty());
}

#[test]
fn selection_scope_multi_block_skips_disabled_blocks() {
    let mut scope = SelectionScope::new();
    scope.register_block(10, "Hello café", true);
    scope.register_block(20, "NON-SELECTABLE BADGE", false);
    scope.register_block(30, "World 🚀!", true);

    // `select_all` spans first to last selectable block and omits block 20.
    scope.select_all();
    assert_eq!(scope.selected_text(), "Hello café\nWorld 🚀!");

    // Partial cross-block range (including Unicode chars) skips disabled middle block.
    scope.set_range(SelectionRange {
        start_node: 10,
        start_char: 6,
        end_node: 30,
        end_char: 7,
    });
    assert_eq!(scope.selected_text(), "café\nWorld 🚀");

    // Reverse-order drag normalizes identically.
    scope.set_range(SelectionRange {
        start_node: 30,
        start_char: 7,
        end_node: 10,
        end_char: 6,
    });
    assert_eq!(scope.selected_text(), "café\nWorld 🚀");

    // Selecting solely within a disabled block yields empty string.
    scope.set_range(SelectionRange {
        start_node: 20,
        start_char: 0,
        end_node: 20,
        end_char: 5,
    });
    assert_eq!(scope.selected_text(), "");

    // `clear()` clears active selection without dropping registered blocks.
    scope.clear();
    assert_eq!(scope.range(), None);
    assert_eq!(scope.selected_text(), "");
    assert_eq!(scope.blocks().len(), 3);
}

#[test]
fn selection_container_and_disable_selection_nesting() {
    assert!(!is_selection_enabled());

    let theme = ThemeTokens::dark();
    let tree = selection_container(|| {
        assert!(is_selection_enabled());
        col![4.0;
            themed_text("Selectable line 1"),
            disable_selection(|| {
                assert!(!is_selection_enabled());
                themed_text("Disabled button label")
            }),
            {
                assert!(is_selection_enabled());
                themed_text("Selectable line 2")
            },
        ]
    });

    assert!(!is_selection_enabled());

    let mut app = AstraApp::new(theme, StyleSheet::default());
    app.mount_and_render(tree, viewport());
    assert!(!app.display_list().commands.is_empty());
}
