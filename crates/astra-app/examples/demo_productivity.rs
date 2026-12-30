//! Live Demo: Productivity & Communication Suite
//! (Apple Mail 3-Pane Reader, Week Time-Grid Calendar, and Miller-Column Finder + QuickLook).
//!
//! Run with:
//! `cargo run -p astra-app --example demo_productivity`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SuiteTab {
    Mail,
    Calendar,
    Finder,
}

fn seed_mail() -> MailState {
    MailState::new(vec![
        MailThread {
            id: 1,
            mailbox: MailboxKind::Inbox,
            subject: "Astra UI v0.2 — Feature-Gated Widget Suites".into(),
            snippet: "All 16 opt-in Cargo features and 300+ unit tests are green.".into(),
            unread: true,
            starred: true,
            labels: vec!["Release".into(), "Engineering".into()],
            messages: vec![
                MailMessage {
                    id: 101,
                    sender: "Clifton <clifton@astra.dev>".into(),
                    timestamp: "09:14".into(),
                    body: "We finished splitting Spreadsheet, Video NLE, Terminal, and Productivity \
                           into standalone opt-in Cargo features while keeping `default = [\"full\"]`."
                        .into(),
                    attachments: vec!["astra-architecture.pdf".into()],
                },
                MailMessage {
                    id: 102,
                    sender: "Maya <maya@astra.dev>".into(),
                    timestamp: "09:42".into(),
                    body: "Awesome — zero-cost builds with `--no-default-features` are super fast now."
                        .into(),
                    attachments: vec![],
                },
            ],
        },
        MailThread {
            id: 2,
            mailbox: MailboxKind::Inbox,
            subject: "Design Review: Liquid Glass & Miller Columns".into(),
            snippet: "Updated contrast tokens for dark mode panels and QuickLook.".into(),
            unread: true,
            starred: false,
            labels: vec!["Design".into()],
            messages: vec![MailMessage {
                id: 201,
                sender: "Elena <elena@astra.dev>".into(),
                timestamp: "Yesterday".into(),
                body: "Please check the updated 12px column gutters and focus rings in the Finder view."
                    .into(),
                attachments: vec!["tokens-v3.json".into()],
            }],
        },
        MailThread {
            id: 3,
            mailbox: MailboxKind::Sent,
            subject: "Q1 Roadmap & Demo Showcase".into(),
            snippet: "16 runnable examples covering creative, IDE, finance, and productivity.".into(),
            unread: false,
            starred: false,
            labels: vec!["Roadmap".into()],
            messages: vec![MailMessage {
                id: 301,
                sender: "You".into(),
                timestamp: "Dec 27".into(),
                body: "Attached is the full list of runnable `cargo run -p astra-app --example` demos."
                    .into(),
                attachments: vec![],
            }],
        },
    ])
}

fn seed_calendar() -> CalendarWeekState {
    let mut cal = CalendarWeekState::new("Dec 28 – Jan 3");
    cal.events = vec![
        CalendarEvent::new(1, "Core Standup", 0, 9 * 60, 9 * 60 + 45, Color::rgba(0.22, 0.52, 0.92, 0.9)),
        CalendarEvent::new(2, "Renderer Sync", 1, 10 * 60, 11 * 60 + 30, Color::rgba(0.20, 0.72, 0.50, 0.9)),
        CalendarEvent::new(3, "1:1 Design Crit", 1, 10 * 60 + 30, 11 * 60 + 30, Color::rgba(0.84, 0.44, 0.24, 0.9)),
        CalendarEvent::new(4, "WGPU Perf Audit", 2, 13 * 60, 15 * 60, Color::rgba(0.58, 0.36, 0.88, 0.9)),
        CalendarEvent::new(5, "Release Dry-Run", 4, 14 * 60, 16 * 60, Color::rgba(0.88, 0.30, 0.46, 0.9)),
    ];
    cal.selected_event = Some(2);
    cal
}

fn seed_finder() -> MillerBrowserState {
    let root = FsNode::folder(
        "astra-ui",
        vec![
            FsNode::folder(
                "crates",
                vec![
                    FsNode::folder(
                        "astra",
                        vec![
                            FsNode::file(
                                "Cargo.toml",
                                FsEntryKind::Document,
                                1_512,
                                "Today 09:30",
                                "[package]\nname = \"astra\"\nversion = \"0.1.0\"\n[features]\ndefault = [\"full\"]",
                            ),
                            FsNode::file(
                                "prelude.rs",
                                FsEntryKind::Code,
                                9_120,
                                "Today 09:32",
                                "pub use crate::ui_widgets::productivity::*;\npub use astra_style_layout::Color;",
                            ),
                        ],
                    ),
                    FsNode::folder(
                        "astra-app",
                        vec![FsNode::file(
                            "demo_productivity.rs",
                            FsEntryKind::Code,
                            7_420,
                            "Today 09:40",
                            "// Mail + Week Calendar + Miller-Column Finder live demo",
                        )],
                    ),
                ],
            ),
            FsNode::folder(
                "assets",
                vec![
                    FsNode::file("icon-glass.png", FsEntryKind::Image, 48_200, "Dec 26", "512x512 RGBA8 PNG"),
                    FsNode::file("release-bundle.zip", FsEntryKind::Archive, 2_410_000, "Dec 27", "42 entries compressed"),
                ],
            ),
            FsNode::file(
                "README.md",
                FsEntryKind::Document,
                6_340,
                "Dec 27",
                "# Astra UI\nProgressive disclosure: clear defaults with opt-in domain widget suites.",
            ),
        ],
    );
    let mut browser = MillerBrowserState::new(root);
    browser.select_in_column(1, 0);
    browser.select_in_column(2, 0);
    browser
}

fn mail_tab_view(
    mail: Rc<RefCell<MailState>>,
    bump: impl Fn() + Copy + 'static,
    theme: &ThemeTokens,
) -> impl View {
    let controls = HStack::new(8.0)
        .push(button("Inbox").style(ButtonStyle::Secondary).on_click({
            let mail = Rc::clone(&mail);
            move || {
                let mut m = mail.borrow_mut();
                m.active_mailbox = MailboxKind::Inbox;
                m.selected_thread = m.filtered_threads().first().map(|t| t.id);
                bump();
            }
        }))
        .push(button("Starred").style(ButtonStyle::Secondary).on_click({
            let mail = Rc::clone(&mail);
            move || {
                let mut m = mail.borrow_mut();
                m.active_mailbox = MailboxKind::Starred;
                m.selected_thread = m.filtered_threads().first().map(|t| t.id);
                bump();
            }
        }))
        .push(button("Archive").style(ButtonStyle::Secondary).on_click({
            let mail = Rc::clone(&mail);
            move || {
                let mut m = mail.borrow_mut();
                if let Some(id) = m.selected_thread {
                    m.archive_thread(id);
                    m.selected_thread = m.filtered_threads().first().map(|t| t.id);
                }
                bump();
            }
        }))
        .push(button("Toggle Star").style(ButtonStyle::Primary).on_click({
            let mail = Rc::clone(&mail);
            move || {
                let mut m = mail.borrow_mut();
                if let Some(id) = m.selected_thread {
                    m.toggle_star(id);
                }
                bump();
            }
        }))
        .push(button("Next Thread").style(ButtonStyle::Secondary).on_click({
            let mail = Rc::clone(&mail);
            move || {
                let mut m = mail.borrow_mut();
                let ids: Vec<u64> = m.filtered_threads().iter().map(|t| t.id).collect();
                if !ids.is_empty() {
                    let cur = m.selected_thread.and_then(|id| ids.iter().position(|x| *x == id)).unwrap_or(0);
                    let next = ids[(cur + 1) % ids.len()];
                    m.selected_thread = Some(next);
                    m.mark_read(next, false);
                }
                bump();
            }
        }));

    let state = mail.borrow();
    let panes = HStack::new(10.0)
        .push(mail_sidebar_view(&state, theme))
        .push(mail_thread_list_view(&state, theme))
        .push(mail_reader_view(&state, theme).flex_grow(1.0));

    VStack::new(10.0).push(controls).push(panes)
}

fn calendar_tab_view(
    cal: Rc<RefCell<CalendarWeekState>>,
    bump: impl Fn() + Copy + 'static,
) -> impl View {
    let cal_draw = Rc::clone(&cal);
    let cal_ptr = Rc::clone(&cal);
    let grid = interactive_canvas_view(
        "productivity_calendar_week",
        980.0,
        460.0,
        move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_calendar_week_grid(&mut ctx, &cal_draw.borrow(), &ThemeTokens::dark());
        },
        move |ev| {
            if let CanvasPointerEvent::Down { x, y, .. } = ev {
                let mut c = cal_ptr.borrow_mut();
                if let Some(hit) = hit_test_calendar_grid(&c, x, y, Rect::new(0.0, 0.0, 980.0, 460.0)) {
                    if let Some(eid) = hit.event_id {
                        c.selected_event = Some(eid);
                    } else if let Some(sel) = c.selected_event {
                        c.move_event(sel, hit.day_index, hit.minute);
                    }
                    bump();
                }
            }
        },
    );

    let controls = HStack::new(8.0)
        .push(button("+30m Duration").style(ButtonStyle::Primary).on_click({
            let cal = Rc::clone(&cal);
            move || {
                let mut c = cal.borrow_mut();
                if let Some(id) = c.selected_event {
                    c.resize_event(id, 30);
                }
                bump();
            }
        }))
        .push(button("-15m Duration").style(ButtonStyle::Secondary).on_click({
            let cal = Rc::clone(&cal);
            move || {
                let mut c = cal.borrow_mut();
                if let Some(id) = c.selected_event {
                    c.resize_event(id, -15);
                }
                bump();
            }
        }))
        .push(button("Add Quick Sync").style(ButtonStyle::Secondary).on_click({
            let cal = Rc::clone(&cal);
            move || {
                let mut c = cal.borrow_mut();
                let next_id = c.events.iter().map(|e| e.id).max().unwrap_or(0) + 1;
                let day = (next_id as usize) % 5;
                c.events.push(CalendarEvent::new(
                    next_id,
                    format!("Sync #{next_id}"),
                    day,
                    11 * 60,
                    12 * 60,
                    Color::rgba(0.26, 0.64, 0.94, 0.9),
                ));
                c.selected_event = Some(next_id);
                bump();
            }
        }));

    let caption = Text::new("Tip: Click any event to select it, then click any empty time slot to move it (15-min snap).")
        .font_size(11.5);

    VStack::new(10.0).push(controls).push(caption).push(grid)
}

fn finder_tab_view(
    finder: Rc<RefCell<MillerBrowserState>>,
    bump: impl Fn() + Copy + 'static,
    theme: &ThemeTokens,
) -> impl View {
    let controls = HStack::new(8.0)
        .push(button("Next Sibling").style(ButtonStyle::Primary).on_click({
            let finder = Rc::clone(&finder);
            move || {
                let mut f = finder.borrow_mut();
                let depth = f.selected_path.len().saturating_sub(1);
                let cols = f.columns();
                if let Some((items, sel)) = cols.get(depth) {
                    if !items.is_empty() {
                        let next = (sel.unwrap_or(0) + 1) % items.len();
                        f.select_in_column(depth, next);
                    }
                }
                bump();
            }
        }))
        .push(button("Up One Level").style(ButtonStyle::Secondary).on_click({
            let finder = Rc::clone(&finder);
            move || {
                let mut f = finder.borrow_mut();
                if f.selected_path.len() > 1 {
                    f.selected_path.pop();
                }
                bump();
            }
        }))
        .push(button("Drill Into Folder").style(ButtonStyle::Secondary).on_click({
            let finder = Rc::clone(&finder);
            move || {
                let mut f = finder.borrow_mut();
                let can_drill = f
                    .selected_node()
                    .map(|n| n.kind == FsEntryKind::Folder && !n.children.is_empty())
                    .unwrap_or(false);
                if can_drill {
                    let next_depth = f.selected_path.len();
                    f.select_in_column(next_depth, 0);
                }
                bump();
            }
        }))
        .push(button("Toggle QuickLook").style(ButtonStyle::Secondary).on_click({
            let finder = Rc::clone(&finder);
            move || {
                let mut f = finder.borrow_mut();
                f.quicklook_open = !f.quicklook_open;
                bump();
            }
        }));

    let state = finder.borrow();
    let mut body = HStack::new(12.0).push(miller_columns_view(&state, theme));
    if state.quicklook_open {
        body = body.push(quicklook_preview_view(&state, theme));
    }

    VStack::new(10.0)
        .push(controls)
        .push(finder_breadcrumb_view(&state, theme))
        .push(body)
}

fn main() {
    let tab = signal(SuiteTab::Mail);
    let tick = signal(0_u64);
    let mail = Rc::new(RefCell::new(seed_mail()));
    let cal = Rc::new(RefCell::new(seed_calendar()));
    let finder = Rc::new(RefCell::new(seed_finder()));

    let cfg = AppConfig::default()
        .title("Astra UI — Productivity Suite (Mail, Week Calendar, Miller Finder)")
        .size(1140.0, 680.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let active = tab.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let header = HStack::new(8.0)
            .push(button("Mail (3-Pane)").style(if active == SuiteTab::Mail { ButtonStyle::Primary } else { ButtonStyle::Secondary }).selected(active == SuiteTab::Mail).on_click(move || tab.set(SuiteTab::Mail)))
            .push(button("Calendar (Week Grid)").style(if active == SuiteTab::Calendar { ButtonStyle::Primary } else { ButtonStyle::Secondary }).selected(active == SuiteTab::Calendar).on_click(move || tab.set(SuiteTab::Calendar)))
            .push(button("Finder (Miller Columns)").style(if active == SuiteTab::Finder { ButtonStyle::Primary } else { ButtonStyle::Secondary }).selected(active == SuiteTab::Finder).on_click(move || tab.set(SuiteTab::Finder)));

        let mut root = VStack::new(12.0)
            .push(Text::new("Productivity & Communication Suite").font_size(18.0))
            .push(header);

        root = match active {
            SuiteTab::Mail => root.push(mail_tab_view(Rc::clone(&mail), bump, &theme)),
            SuiteTab::Calendar => root.push(calendar_tab_view(Rc::clone(&cal), bump)),
            SuiteTab::Finder => root.push(finder_tab_view(Rc::clone(&finder), bump, &theme)),
        };

        container(root).pad(14.0).background(theme.background)
    });
}
