//! Live Demo: Cross-Platform System Clock App (OCP PortingKit + OS Alarm & Notification Ports).
//!
//! Switch between macOS, iOS, Android, and Windows strategies at runtime to see
//! dialog button order, icons, and OS service dispatch adapt live.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_system_clock`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};
use astra_platform::{
    AlarmSpec, ClockAlarmPort, CrossPlatformClockService, CrossPlatformNotificationService,
    NotificationPriority, OsServiceRegistry, RichNotification, SystemSound,
};
use std::cell::RefCell;
use std::rc::Rc;

fn main() {
    let services = Rc::new(RefCell::new(OsServiceRegistry::with_default_host()));
    let family = signal(PlatformFamily::MacOs);
    let log = signal("Click 'Schedule 07:00 Alarm' or switch OS strategy above.".to_string());

    let cfg = AppConfig::default()
        .title("Astra UI — Cross-Platform System Clock & OS Services Demo")
        .size(860.0, 560.0);

    run_app(cfg, move || {
        let active = family.get();
        let kit = PortingKit::new(builtin_strategy(active), true);
        let theme = kit.theme();

        let os_switcher = HStack::new(8.0)
            .push(
                button("macOS")
                    .style(if active == PlatformFamily::MacOs { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == PlatformFamily::MacOs)
                    .on_click(move || family.set(PlatformFamily::MacOs)),
            )
            .push(
                button("iOS")
                    .style(if active == PlatformFamily::IOs { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == PlatformFamily::IOs)
                    .on_click(move || family.set(PlatformFamily::IOs)),
            )
            .push(
                button("Android")
                    .style(if active == PlatformFamily::Android { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == PlatformFamily::Android)
                    .on_click(move || family.set(PlatformFamily::Android)),
            )
            .push(
                button("Windows")
                    .style(if active == PlatformFamily::Windows { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                    .selected(active == PlatformFamily::Windows)
                    .on_click(move || family.set(PlatformFamily::Windows)),
            );

        let actions = HStack::new(10.0)
            .push(button("Schedule 07:00 Alarm").style(ButtonStyle::Primary).on_click({
                let services = Rc::clone(&services);
                move || {
                    let mut reg = services.borrow_mut();
                    if let Some(clock) = reg.service_mut::<CrossPlatformClockService>() {
                        let res = clock.schedule_alarm(AlarmSpec {
                            id: "morning_7am".into(),
                            label: "Wake Up (Astra)".into(),
                            hour: 7,
                            minute: 0,
                            repeat_days_mask: 0b011_1110,
                            enabled: true,
                            sound: SystemSound::Alarm,
                            snooze_minutes: 9,
                        });
                        log.set(format!("Alarm dispatch: {res:?}"));
                    }
                }
            }))
            .push(button("Send Rich Notification").style(ButtonStyle::Secondary).on_click({
                let services = Rc::clone(&services);
                move || {
                    let mut reg = services.borrow_mut();
                    if let Some(notif) = reg.service_mut::<CrossPlatformNotificationService>() {
                        let req = RichNotification::new(
                            "alarm_preview",
                            "Alarm Set for 07:00",
                            "Cross-platform native driver armed.",
                        )
                        .with_channel("alarms")
                        .with_priority(NotificationPriority::High);
                        let res = notif.send(req);
                        log.set(format!("Notification dispatch: {res:?}"));
                    }
                }
            }));

        let settings_view = kit.render_pattern(&SystemPattern::SettingsSection {
            title: format!("Clock Preferences ({active:?})"),
            rows: vec![
                SettingRow::Toggle {
                    title: "24-Hour Time".into(),
                    subtitle: Some("Uses native OS locale formatting".into()),
                    icon: Some("clock".into()),
                    value: true,
                },
                SettingRow::Value {
                    title: "Active Alarm Driver".into(),
                    value: "CrossPlatformClockService".into(),
                    icon: Some("bell".into()),
                },
            ],
        });

        let dialog_view = kit.render_pattern(&SystemPattern::Dialog {
            title: "Delete 07:00 Alarm?".into(),
            message: "Notice button order flips automatically between macOS/iOS and Windows.".into(),
            primary_label: "Delete".into(),
            secondary_label: "Cancel".into(),
            destructive: true,
        });

        VStack::new(14.0)
            .push(Text::new("Cross-Platform System Clock • OCP PortingKit + OsServiceRegistry").font_size(15.0))
            .push(os_switcher)
            .push(actions)
            .push(settings_view)
            .push(dialog_view)
            .push(container(Text::new(log.get()).font_size(12.0)).pad(10.0).rounded(8.0).background(theme.surface))
            .pad(20.0)
    });
}
