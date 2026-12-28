use super::*;
use astra_style_layout::Constraints;
use astra_widgets::{CircularProgress, ProgressBar};

fn viewport() -> Constraints {
    Constraints {
        max_width: 960.0,
        max_height: 640.0,
    }
}

#[test]
fn indeterminate_progress_and_skeleton_animate_with_phase() {
    let theme = ThemeTokens::dark();
    let mut app_a = AstraApp::new(theme.clone(), StyleSheet::default());
    set_paint_animation_phase(0.1, false);
    app_a.mount_and_render(
        col![8.0;
            ProgressBar::indeterminate(),
            CircularProgress::indeterminate(),
            skeleton(120.0, 16.0),
        ],
        viewport(),
    );
    let cmds_a = app_a.display_list().commands.clone();

    let mut app_b = AstraApp::new(theme, StyleSheet::default());
    set_paint_animation_phase(0.65, false);
    app_b.mount_and_render(
        col![8.0;
            ProgressBar::indeterminate(),
            CircularProgress::indeterminate(),
            skeleton(120.0, 16.0),
        ],
        viewport(),
    );
    let cmds_b = app_b.display_list().commands.clone();
    set_paint_animation_phase(0.0, false);

    assert_ne!(cmds_a, cmds_b, "indeterminate controls and skeleton should animate across frames");
}

#[test]
fn password_and_otp_pin_states_mask_and_collect_digits() {
    let mut pw = PasswordFieldState::new();
    pw.value = "hunter2".into();
    assert_eq!(pw.display_text(), "•••••••");
    pw.toggle_reveal();
    assert_eq!(pw.display_text(), "hunter2");

    let mut otp = OtpPinState::new(6, true);
    otp.push_str("12-34 5678");
    assert!(otp.is_complete());
    assert_eq!(otp.code(), "123456");
    otp.backspace();
    assert!(!otp.is_complete());
}

#[test]
fn navigation_chrome_and_notification_center_work() {
    let mut nc = NotificationCenterState::new();
    let id = nc.push("Build", "Compiled", "0 warnings", CalloutSeverity::Success);
    nc.push("Runtime", "FEX ready", "HW TSO active", CalloutSeverity::Info);
    assert_eq!(nc.unread_count(), 2);
    nc.mark_all_read();
    assert_eq!(nc.unread_count(), 0);
    nc.dismiss(id);
    assert_eq!(nc.entries().len(), 1);

    let picker = FilePickerRequest::open_file("Select DLL").with_filter("DLL", &["dll"]);
    assert_eq!(picker.filters.len(), 1);
    let tray = SystemTrayConfig::new("play", "YAAGL").item("launch", "Launch");
    assert_eq!(tray.menu_items.len(), 1);
}

#[test]
fn time_picker_combo_box_command_palette_and_views_mount() {
    let mut tp = TimePickerState::new(23, 55, true);
    tp.add_minutes(10);
    assert_eq!(tp.formatted(), "00:05");

    let mut cb = ComboBoxState::new(vec!["Rust".into(), "Metal".into(), "WGPU".into()], true);
    cb.query = "me".into();
    assert_eq!(cb.filtered_options(), vec!["Metal"]);
    cb.toggle("Metal");
    assert_eq!(cb.selected, vec!["Metal"]);

    let mut pal = CommandPaletteState::new(vec![
        PaletteCommand { id: "a".into(), label: "Open File".into(), shortcut: Some("⌘P".into()) },
        PaletteCommand { id: "b".into(), label: "Toggle Theme".into(), shortcut: None },
    ]);
    pal.move_selection(1);
    assert_eq!(pal.selected, 1);

    let theme = ThemeTokens::dark();
    let pw = PasswordFieldState::new();
    let otp = OtpPinState::new(4, false);
    let nc = NotificationCenterState::new();
    let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
    app.mount_and_render(
        col![10.0;
            password_field(&theme, &pw, "Password", || {}),
            otp_pin_field(&theme, &otp),
            breadcrumb(&theme, &["Home", "Settings", "DXMT"], |_| {}),
            pagination(&theme, 1, 5, |_| {}),
            stepper(&theme, &["Download", "Verify", "Launch"], 1),
            callout_banner(&theme, CalloutSeverity::Warning, "HUD On", "Metal HUD lowers FPS"),
            time_picker(&theme, tp, |_| {}, |_| {}),
            combo_box(&theme, &cb, |_| {}),
            meter_gauge(&theme, "VRAM", 24.0, 36.0, "GB"),
            notification_center(&theme, &nc, || {}),
            command_palette(&theme, &pal, |_| {}),
        ],
        viewport(),
    );
    assert!(!app.display_list().commands.is_empty());
}
