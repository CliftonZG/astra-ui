//! [`DockView`] builder: renders a borrowed [`DockLayout`] into the retained node graph.
//!
//! Entered via [`dock`] (explicit titles via `.titles(..)`) or [`dock_titled`] (`T: Display`).
//! The emitted node is a `"Dock"` container holding one `"DockPane"` per pane plus one
//! `"SplitDivider"` per internal boundary. Each pane is a `"DockTabBar"` of tab items over the
//! active tab's content.
//!
//! Interaction follows P1/P0: tab items and close affordances carry an `on_click` action that
//! flows through the unified command path; dividers reuse the P0 `"SplitDivider"` machinery. The
//! view never mutates the model; it reports resolved caller actions built from `command_prefix`.

use crate::core::view::{View, ViewId, ViewModifier, ViewNode};
use crate::pane_grid::{PaneId, PaneRect};
use crate::semantics::SemanticsRoleTag;
use crate::split_pane::DividerStyle;
use std::fmt::Display;

use super::model::{DockLayout, DockPanel};
use super::spec::{BoundaryAxis, DockPaneRect, DockSpec};

type TitleFn<'a, T> = Box<dyn Fn(&T) -> String + 'a>;
type DirtyFn<'a, T> = Box<dyn Fn(&T) -> bool + 'a>;
type IconFn<'a, T> = Box<dyn Fn(&T) -> Option<String> + 'a>;

/// Interactive dock builder wrapping a borrowed [`DockLayout`].
///
/// Construct with [`dock`] / [`dock_titled`], chain builder methods, then place it in any view
/// tree (it implements [`View`]). `size(..)` and a title source are required before rendering.
pub struct DockView<'a, T, F> {
    layout: &'a DockLayout<T>,
    content: F,
    titles: Option<TitleFn<'a, T>>,
    tab_keys: Option<TitleFn<'a, T>>,
    dirty: Option<DirtyFn<'a, T>>,
    icons: Option<IconFn<'a, T>>,
    divider: DividerStyle,
    command_prefix: String,
    tab_bar_height: f32,
    keyboard_step: f32,
    width: f32,
    height: f32,
}

/// Enters the dock builder with an explicit per-tab content closure.
///
/// `content(&tab)` builds the active tab's body for each pane. Provide `.titles(..)` (or use
/// [`dock_titled`] for `T: Display`) and `.size(w, h)` before placing the view.
#[must_use]
pub fn dock<T, F, V>(layout: &DockLayout<T>, content: F) -> DockView<'_, T, F>
where
    T: Clone + PartialEq,
    F: Fn(&T) -> V,
    V: View,
{
    DockView {
        layout,
        content,
        titles: None,
        tab_keys: None,
        dirty: None,
        icons: None,
        divider: DividerStyle::default(),
        command_prefix: "dock".to_string(),
        tab_bar_height: 28.0,
        keyboard_step: 0.02,
        width: 0.0,
        height: 0.0,
    }
}

/// Convenience entry point for `T: Display`: tab titles come from `ToString`. Still requires
/// `.size(w, h)` before rendering.
#[must_use]
pub fn dock_titled<T, F, V>(layout: &DockLayout<T>, content: F) -> DockView<'_, T, F>
where
    T: Clone + PartialEq + Display,
    F: Fn(&T) -> V,
    V: View,
{
    dock(layout, content).titles(|t: &T| t.to_string())
}

impl<'a, T, F, V> DockView<'a, T, F>
where
    T: Clone + PartialEq,
    F: Fn(&T) -> V,
    V: View,
{
    /// Bounds the dock lays its panes into. Required in v1 (the model needs concrete bounds).
    #[must_use]
    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.width = w.max(0.0);
        self.height = h.max(0.0);
        self
    }

    /// Divider appearance and hit sizing shared by every pane boundary.
    #[must_use]
    pub fn divider(mut self, style: DividerStyle) -> Self {
        self.divider = DividerStyle {
            thickness: style.thickness.max(0.0),
            handle: style.handle.max(style.thickness.max(0.0)),
        };
        self
    }

    /// Action-id prefix for per-tab activate/close and per-boundary resize actions.
    #[must_use]
    pub fn command_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.command_prefix = prefix.into();
        self
    }

    /// Tab-bar height in logical px (top strip of each pane). Defaults to `28.0`.
    #[must_use]
    pub fn tab_bar_height(mut self, px: f32) -> Self {
        self.tab_bar_height = px.max(0.0);
        self
    }

    /// Keyboard resize step as a fraction of the boundary extent. Defaults to `0.02`.
    #[must_use]
    pub fn keyboard_step(mut self, fraction: f32) -> Self {
        self.keyboard_step = fraction.max(0.0);
        self
    }

    /// Maps each tab value to its display title.
    #[must_use]
    pub fn titles(mut self, titles: impl Fn(&T) -> String + 'a) -> Self {
        self.titles = Some(Box::new(titles));
        self
    }

    /// Maps each tab value to a unique stable key (distinct from its display title).
    ///
    /// Prevents key collisions when two open tabs share the same basename (e.g. `app/mod.rs`
    /// and `shell/mod.rs` both displayed as `"mod.rs"`). Defaults to [`Self::titles`].
    #[must_use]
    pub fn tab_key(mut self, tab_keys: impl Fn(&T) -> String + 'a) -> Self {
        self.tab_keys = Some(Box::new(tab_keys));
        self
    }

    /// Marks tabs returning `true` with a visual dirty-indicator dot beside the tab label.
    #[must_use]
    pub fn dirty(mut self, dirty: impl Fn(&T) -> bool + 'a) -> Self {
        self.dirty = Some(Box::new(dirty));
        self
    }

    /// Optional leading vector icon name (e.g. `"file"`, `"terminal"`) rendered per tab.
    #[must_use]
    pub fn icons(mut self, icons: impl Fn(&T) -> Option<String> + 'a) -> Self {
        self.icons = Some(Box::new(icons));
        self
    }

    fn title_of(&self, tab: &T) -> String {
        match &self.titles {
            Some(f) => f(tab),
            None => String::new(),
        }
    }

    fn key_of(&self, tab: &T, fallback_title: &str) -> String {
        match &self.tab_keys {
            Some(f) => f(tab),
            None => fallback_title.to_string(),
        }
    }

    fn spec(&self, panes_spec: Vec<DockPaneRect>) -> DockSpec {
        DockSpec {
            panes: panes_spec,
            thickness: self.divider.thickness,
            handle: self.divider.handle,
            tab_bar_height: self.tab_bar_height,
            keyboard_step: self.keyboard_step,
        }
    }

    fn tab_item(
        &self,
        pane: PaneId,
        tab: &T,
        title: &str,
        key: &str,
        active: bool,
        id: &mut u64,
    ) -> ViewNode {
        let mut children = Vec::with_capacity(4);
        if let Some(icon_name) = self.icons.as_ref().and_then(|f| f(tab)) {
            let icon_mods = ViewModifier {
                key: Some(format!("{key}#icon")),
                ..ViewModifier::default()
            };
            let mut icon_node = leaf(id, "Icon", Some(icon_name), icon_mods);
            icon_node.spacing = 13.0;
            children.push(icon_node);
        }

        let tab_mods = ViewModifier {
            key: Some(key.to_string()),
            role: Some(SemanticsRoleTag::Tab),
            selected: Some(active),
            on_click: Some(format!("{}:activate:{}:{key}", self.command_prefix, pane.0)),
            ..ViewModifier::default()
        };
        children.push(leaf(id, "DockTab", Some(title.to_string()), tab_mods));

        if self.dirty.as_ref().is_some_and(|f| f(tab)) {
            let dot_mods = ViewModifier {
                key: Some(format!("{key}#dirty")),
                corner_radius: Some(3.0),
                a11y_label: Some(format!("{title} (unsaved)")),
                ..ViewModifier::default()
            };
            let mut dot_node = leaf(id, "Dot", None, dot_mods);
            dot_node.spacing = 6.0;
            children.push(dot_node);
        }

        let close_mods = ViewModifier {
            key: Some(format!("{key}#close")),
            role: Some(SemanticsRoleTag::Button),
            on_click: Some(format!("{}:close:{}:{key}", self.command_prefix, pane.0)),
            a11y_label: Some(format!("Close {title}")),
            width: Some(18.0),
            height: Some(18.0),
            ..ViewModifier::default()
        };
        children.push(leaf(id, "Button", Some("\u{00d7}".to_string()), close_mods));

        let mut item = container(id, "DockTabItem", children);
        item.spacing = 4.0;
        item.modifiers.key = Some(format!("{key}#item"));
        item.modifiers.align_items = Some(crate::CrossAlign::Center);
        item
    }

    fn pane_node(&self, pane: PaneId, panel: &DockPanel<T>, id: &mut u64) -> ViewNode {
        let mut items = Vec::with_capacity(panel.tabs.len());
        for tab in &panel.tabs {
            let title = self.title_of(tab);
            let raw_key = self.key_of(tab, &title);
            let key = format!("{}:{raw_key}", pane.0);
            let active = panel.active.as_ref() == Some(tab);
            items.push(self.tab_item(pane, tab, &title, &key, active, id));
        }
        let mut tab_bar = container(id, "DockTabBar", items);
        tab_bar.modifiers.role = Some(SemanticsRoleTag::TabList);

        let content = match panel.active.as_ref() {
            Some(tab) => (self.content)(tab).into_node(id),
            None => container(id, "Container", Vec::new()),
        };
        let mut node = container(id, "DockPane", vec![tab_bar, content]);
        node.modifiers.key = Some(format!("pane:{}", pane.0));
        node
    }

    fn divider_node(&self, axis: BoundaryAxis, ratio: f32, key: &str, id: &mut u64) -> ViewNode {
        let ax = match axis {
            BoundaryAxis::Vertical => "H",
            BoundaryAxis::Horizontal => "V",
        };
        let label = format!("{ax}:{:.1}:{ratio:.4}", self.divider.thickness);
        let mods = ViewModifier {
            key: Some(key.to_string()),
            on_click: Some(format!("{}:resize:{key}", self.command_prefix)),
            ..ViewModifier::default()
        };
        leaf(id, "SplitDivider", Some(label), mods)
    }
}

fn leaf(id: &mut u64, kind: &str, label: Option<String>, modifiers: ViewModifier) -> ViewNode {
    let node_id = ViewId(*id);
    *id += 1;
    ViewNode {
        id: node_id,
        kind: kind.into(),
        label: label.map(Into::into),
        spacing: 0.0,
        modifiers,
        children: Vec::new(),
    }
}

fn container(id: &mut u64, kind: &str, children: Vec<ViewNode>) -> ViewNode {
    let node_id = ViewId(*id);
    *id += 1;
    ViewNode {
        id: node_id,
        kind: kind.into(),
        label: None,
        spacing: 0.0,
        modifiers: ViewModifier::default(),
        children,
    }
}

impl<'a, T, F, V> View for DockView<'a, T, F>
where
    T: Clone + PartialEq,
    F: Fn(&T) -> V,
    V: View,
{
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let root_id = ViewId(*next_id);
        *next_id += 1;
        let bounds = PaneRect {
            x: 0.0,
            y: 0.0,
            width: self.width,
            height: self.height,
        };
        let placements = self.layout.layout(bounds);
        let panes_spec: Vec<DockPaneRect> = placements
            .iter()
            .map(|(id, rect)| DockPaneRect {
                id: *id,
                rect: *rect,
            })
            .collect();
        let spec = self.spec(panes_spec);

        let mut children: Vec<ViewNode> = Vec::new();
        for (id, _rect) in &placements {
            if let Some(panel) = self.layout.panel(*id) {
                children.push(self.pane_node(*id, panel, next_id));
            }
        }
        for boundary in spec.boundaries() {
            children.push(self.divider_node(
                boundary.axis,
                boundary.ratio,
                &boundary.key(),
                next_id,
            ));
        }

        ViewNode {
            id: root_id,
            kind: "Dock".into(),
            label: Some(spec.encode().into()),
            spacing: 0.0,
            modifiers: ViewModifier {
                width: Some(self.width),
                height: Some(self.height),
                ..ViewModifier::default()
            },
            children,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Text;
    use crate::pane_grid::SplitAxis;

    fn two_pane() -> DockLayout<String> {
        let (mut dock, _p1) = DockLayout::new(vec!["a.rs".to_string(), "b.rs".to_string()]);
        dock.split_with_tab(&"b.rs".to_string(), SplitAxis::Horizontal);
        dock
    }

    #[test]
    fn emits_dock_with_pane_per_leaf_and_a_divider() {
        let model = two_pane();
        let view = dock(&model, |t| Text::new(t.clone()))
            .titles(|t| t.clone())
            .size(400.0, 200.0);
        let mut next = 1;
        let node = view.into_node(&mut next);
        assert_eq!(node.kind, "Dock");
        let panes = node
            .children
            .iter()
            .filter(|c| c.kind == "DockPane")
            .count();
        let dividers = node
            .children
            .iter()
            .filter(|c| c.kind == "SplitDivider")
            .count();
        assert_eq!(panes, 2);
        assert_eq!(dividers, 1);
    }

    #[test]
    fn each_pane_has_a_tab_bar_with_the_active_tab_selected() {
        let model = two_pane();
        let view = dock(&model, |t| Text::new(t.clone()))
            .titles(|t| t.clone())
            .size(400.0, 200.0);
        let mut next = 1;
        let node = view.into_node(&mut next);
        for pane in node.children.iter().filter(|c| c.kind == "DockPane") {
            let bar = pane
                .children
                .iter()
                .find(|c| c.kind == "DockTabBar")
                .expect("tab bar");
            let selected = bar
                .children
                .iter()
                .flat_map(|item| item.children.iter())
                .filter(|c| c.kind == "DockTab")
                .filter(|c| c.modifiers.selected == Some(true))
                .count();
            assert_eq!(selected, 1, "exactly one active tab per pane");
        }
    }

    #[test]
    fn dock_titled_uses_display() {
        let model = two_pane();
        let view = dock_titled(&model, |t: &String| Text::new(t.clone())).size(400.0, 200.0);
        let mut next = 1;
        let node = view.into_node(&mut next);
        assert_eq!(node.kind, "Dock");
    }
}
