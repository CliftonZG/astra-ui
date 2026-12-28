//! Opt-in action menu (`MenuButton` with nested submenus) and `HamburgerMenu` drawer primitives.

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::SemanticsRoleTag;

fn with_alpha(c: Color, a: f32) -> Color {
    Color::rgba(c.r, c.g, c.b, a)
}

/// Action entry inside a [`menu_button`] popup, optionally carrying nested submenu items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuActionItem {
    pub id: String,
    pub label: String,
    pub icon_name: Option<String>,
    pub shortcut: Option<String>,
    pub destructive: bool,
    pub disabled: bool,
    pub submenu: Vec<MenuActionItem>,
}

impl MenuActionItem {
    #[must_use]
    pub fn action(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon_name: None,
            shortcut: None,
            destructive: false,
            disabled: false,
            submenu: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_icon(mut self, name: impl Into<String>) -> Self {
        self.icon_name = Some(name.into());
        self
    }

    #[must_use]
    pub fn with_shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    #[must_use]
    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    #[must_use]
    pub fn with_submenu(mut self, items: Vec<MenuActionItem>) -> Self {
        self.submenu = items;
        self
    }

    #[must_use]
    pub fn has_submenu(&self) -> bool {
        !self.submenu.is_empty()
    }
}

/// Open/collapsed state for a [`menu_button`] and its active nested submenu index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuButtonState {
    pub open: bool,
    pub open_submenu_index: Option<usize>,
}

impl MenuButtonState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.open_submenu_index = None;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.open_submenu_index = None;
    }

    pub fn toggle_submenu(&mut self, index: usize) {
        if self.open_submenu_index == Some(index) {
            self.open_submenu_index = None;
        } else {
            self.open_submenu_index = Some(index);
        }
    }
}

fn render_menu_list(
    theme: &ThemeTokens,
    items: &[MenuActionItem],
    active_submenu: Option<usize>,
    on_select: impl Fn(String) + Clone + 'static,
    on_toggle_submenu: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let mut rows = vstack(2.0);
    for (idx, item) in items.iter().enumerate() {
        let fg = if item.disabled {
            theme.muted_foreground()
        } else if item.destructive {
            theme.danger()
        } else {
            theme.foreground
        };
        let is_open_sub = active_submenu == Some(idx);
        let bg = if is_open_sub {
            with_alpha(theme.accent, 0.16)
        } else {
            Color::rgba(0.0, 0.0, 0.0, 0.0)
        };

        let mut line = hstack(8.0);
        if let Some(icon_name) = &item.icon_name {
            line = line.push(icon(icon_name, 14.0));
        }
        line = line.push(
            txt!("{}", item.label)
                .font_size(12.5)
                .color(fg)
                .flex_grow(1.0),
        );
        if let Some(sc) = &item.shortcut {
            line = line.push(txt!("{}", sc).font_size(11.0).muted());
        }
        if item.has_submenu() {
            line = line.push(icon("chevron-right", 13.0));
        }

        let sel_cb = on_select.clone();
        let sub_cb = on_toggle_submenu.clone();
        let item_id = item.id.clone();
        let has_sub = item.has_submenu();
        let disabled = item.disabled;

        let row_view = container(line.align_items(CrossAlign::Center).fill_width())
            .pad_xy(10.0, 6.0)
            .rounded(theme.radius_sm())
            .background(bg)
            .fill_width()
            .on_click(move || {
                if disabled {
                    return;
                }
                if has_sub {
                    sub_cb(idx);
                } else {
                    sel_cb(item_id.clone());
                }
            });
        rows = rows.push(row_view);
    }

    container(rows.fill_width())
        .width(220.0)
        .pad(6.0)
        .rounded(theme.radius_md())
        .background(with_alpha(theme.surface, 0.96))
        .border(1.0, theme.border())
        .shadow(16.0, Color::rgba(0.0, 0.0, 0.0, 0.35))
}

/// Action menu button with an optional floating menu panel and one-level nested submenu.
#[must_use]
pub fn menu_button(
    theme: &ThemeTokens,
    trigger_label: &str,
    items: &[MenuActionItem],
    state: &MenuButtonState,
    on_toggle: impl Fn() + 'static,
    on_select: impl Fn(String) + Clone + 'static,
    on_toggle_submenu: impl Fn(usize) + Clone + 'static,
) -> impl View {
    let trigger = container(
        row![6.0;
            txt!("{}", trigger_label).font_size(12.5).semibold(),
            icon("chevron-down", 13.0),
        ]
        .align_items(CrossAlign::Center),
    )
    .pad_xy(12.0, 7.0)
    .rounded(theme.radius_sm())
    .background(theme.surface)
    .border(1.0, if state.open { theme.accent } else { theme.border() })
    .role(SemanticsRoleTag::Button)
    .a11y_label(trigger_label)
    .on_click(on_toggle);

    let mut stack = vstack(6.0).push(trigger);
    if state.open {
        let root_menu = render_menu_list(
            theme,
            items,
            state.open_submenu_index,
            on_select.clone(),
            on_toggle_submenu,
        );
        let mut popup_row = hstack(6.0).push(root_menu);
        if let Some(sub_idx) = state.open_submenu_index {
            if let Some(parent) = items.get(sub_idx).filter(|it| it.has_submenu()) {
                let sub_menu = render_menu_list(
                    theme,
                    &parent.submenu,
                    None,
                    on_select,
                    |_| {},
                );
                popup_row = popup_row.push(sub_menu);
            }
        }
        stack = stack.push(popup_row.align_items(CrossAlign::Start));
    }
    stack
}

/// Accessible hamburger toggle button (`menu` / `close` icon).
#[must_use]
pub fn hamburger_button(
    theme: &ThemeTokens,
    open: bool,
    on_toggle: impl Fn() + 'static,
) -> impl View {
    let icon_name = if open { "close" } else { "menu" };
    let label = if open { "Close menu" } else { "Open menu" };
    container(icon(icon_name, 18.0))
        .pad(8.0)
        .rounded(theme.radius_sm())
        .background(if open {
            with_alpha(theme.accent, 0.16)
        } else {
            theme.surface
        })
        .border(1.0, if open { theme.accent } else { theme.border() })
        .role(SemanticsRoleTag::Button)
        .a11y_label(label)
        .on_click(on_toggle)
}

/// Hamburger menu shell combining a toggleable drawer overlay (with scrim dismissal)
/// over `main_content`.
#[must_use]
pub fn hamburger_menu(
    theme: &ThemeTokens,
    open: bool,
    drawer_width: f32,
    drawer_content: impl View + 'static,
    main_content: impl View + 'static,
    on_dismiss: impl Fn() + 'static,
) -> impl View {
    let mut layer = zstack().push(container(main_content).fill_max_size());
    if open {
        let drawer = container(drawer_content)
            .width(drawer_width.max(180.0))
            .pad(16.0)
            .background(theme.surface)
            .border(1.0, theme.border())
            .shadow(20.0, Color::rgba(0.0, 0.0, 0.0, 0.40))
            .fill_height();

        let scrim = container(spacer())
            .background(Color::rgba(0.0, 0.0, 0.0, 0.45))
            .flex_grow(1.0)
            .fill_height()
            .on_click(on_dismiss);

        layer = layer.push(row![0.0; drawer, scrim].fill_max_size());
    }
    layer.fill_max_size()
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_style_layout::Constraints;

    fn viewport() -> Constraints {
        Constraints {
            max_width: 960.0,
            max_height: 640.0,
        }
    }

    #[test]
    fn menu_button_state_toggles_and_clears_submenu_on_close() {
        let mut state = MenuButtonState::new();
        assert!(!state.open);
        state.toggle();
        assert!(state.open);
        state.toggle_submenu(1);
        assert_eq!(state.open_submenu_index, Some(1));
        state.toggle_submenu(1);
        assert_eq!(state.open_submenu_index, None);
        state.toggle_submenu(0);
        state.close();
        assert!(!state.open);
        assert_eq!(state.open_submenu_index, None);
    }

    #[test]
    fn menu_button_renders_nested_submenu_when_open() {
        let theme = ThemeTokens::dark();
        let items = vec![
            MenuActionItem::action("new", "New File").with_shortcut("⌘N"),
            MenuActionItem::action("export", "Export").with_submenu(vec![
                MenuActionItem::action("png", "Export PNG"),
                MenuActionItem::action("svg", "Export SVG"),
            ]),
            MenuActionItem::action("delete", "Delete").destructive(),
        ];
        let mut state = MenuButtonState::new();
        state.open = true;
        state.open_submenu_index = Some(1);

        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(
            menu_button(&theme, "File", &items, &state, || {}, |_| {}, |_| {}),
            viewport(),
        );
        assert!(app.display_list().commands.len() > 4);
    }

    #[test]
    fn hamburger_button_and_menu_drawer_mount_open_and_closed() {
        let theme = ThemeTokens::dark();
        let mut app_closed = AstraApp::new(theme.clone(), StyleSheet::default());
        app_closed.mount_and_render(
            hamburger_menu(
                &theme,
                false,
                240.0,
                text("Drawer"),
                hamburger_button(&theme, false, || {}),
                || {},
            ),
            viewport(),
        );
        let closed_count = app_closed.display_list().commands.len();

        let mut app_open = AstraApp::new(theme.clone(), StyleSheet::default());
        app_open.mount_and_render(
            hamburger_menu(
                &theme,
                true,
                240.0,
                text("Drawer"),
                hamburger_button(&theme, true, || {}),
                || {},
            ),
            viewport(),
        );
        assert!(app_open.display_list().commands.len() > closed_count);
    }
}
