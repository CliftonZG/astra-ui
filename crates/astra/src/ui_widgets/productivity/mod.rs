//! Productivity & Communication Suite (Apple Mail, Week Time-Grid Calendar, Miller-Column Finder).

pub mod calendar;
pub mod finder;
pub mod mail;

pub use calendar::{
    hit_test_calendar_grid, paint_calendar_week_grid, CalendarEvent, CalendarHit,
    CalendarWeekState, CAL_HEADER_H, CAL_TIME_GUTTER_W,
};
pub use finder::{
    finder_breadcrumb_view, miller_columns_view, quicklook_preview_view, FsEntryKind, FsNode,
    MillerBrowserState,
};
pub use mail::{
    mail_reader_view, mail_sidebar_view, mail_thread_list_view, MailMessage, MailState, MailThread,
    MailboxKind,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::{Color, ThemeTokens};

    #[test]
    fn mail_filtering_star_and_archive_work() {
        let mut mail = MailState::new(vec![
            MailThread {
                id: 1,
                mailbox: MailboxKind::Inbox,
                subject: "Astra 1.0 Release".into(),
                snippet: "All 300 tests green".into(),
                unread: true,
                starred: false,
                labels: vec!["Engineering".into()],
                messages: vec![],
            },
            MailThread {
                id: 2,
                mailbox: MailboxKind::Inbox,
                subject: "Design Sync".into(),
                snippet: "Liquid Glass tokens".into(),
                unread: false,
                starred: true,
                labels: vec![],
                messages: vec![],
            },
        ]);
        assert_eq!(mail.unread_count(MailboxKind::Inbox), 1);
        mail.toggle_star(1);
        mail.active_mailbox = MailboxKind::Starred;
        assert_eq!(mail.filtered_threads().len(), 2);
        mail.archive_thread(1);
        assert_eq!(mail.unread_count(MailboxKind::Inbox), 0);
    }

    #[test]
    fn calendar_overlap_lanes_move_and_paint_work() {
        let mut cal = CalendarWeekState::new("Dec 28 – Jan 3");
        cal.events.push(CalendarEvent::new(1, "Standup", 1, 9 * 60, 10 * 60, Color::BLUE));
        cal.events.push(CalendarEvent::new(
            2,
            "1:1 Sync",
            1,
            9 * 60 + 30,
            10 * 60 + 30,
            Color::rgba(0.24, 0.78, 0.52, 0.9),
        ));
        let lanes = cal.overlap_lanes(1);
        assert_eq!(lanes.get(&1), Some(&(0, 2)));
        assert_eq!(lanes.get(&2), Some(&(1, 2)));

        assert!(cal.move_event(2, 2, 11 * 60 + 4)); // snaps to 11:00
        assert_eq!(cal.events[1].start_minute, 11 * 60);

        let rect = Rect::new(0.0, 0.0, 720.0, 380.0);
        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(rect, &mut dl, None);
            paint_calendar_week_grid(&mut ctx, &cal, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
        assert!(hit_test_calendar_grid(&cal, CAL_TIME_GUTTER_W + 20.0, CAL_HEADER_H + 30.0, rect).is_some());
    }

    #[test]
    fn finder_miller_columns_navigation_works() {
        let root = FsNode::folder(
            "astra-ui",
            vec![FsNode::folder(
                "crates",
                vec![FsNode::file("Cargo.toml", FsEntryKind::Document, 1280, "Today", "[package]")],
            )],
        );
        let mut browser = MillerBrowserState::new(root);
        browser.select_in_column(1, 0);
        assert_eq!(browser.breadcrumb_path(), "astra-ui / crates / Cargo.toml");
        assert_eq!(browser.selected_node().map(|n| n.name.as_str()), Some("Cargo.toml"));
    }
}
