//! Tiny declarative wrapper views inspired by `iced`: `sensor`, `opaque`, `sticky`, `themer`.
//!
//! Each wraps one child and tags the node `kind` so the runtime / painter can apply the
//! behaviour (appear/resize observation, pointer barrier, pinned header, scoped theme).

use crate::view::{View, ViewId, ViewModifier, ViewNode};

type ChildBuilder = Box<dyn FnOnce(&mut u64) -> ViewNode>;

/// Generic single-child wrapper node.
pub struct WrapperView {
    kind: &'static str,
    label: Option<String>,
    pub modifiers: ViewModifier,
    child: ChildBuilder,
}

impl WrapperView {
    fn new(kind: &'static str, label: Option<String>, child: impl View + 'static) -> Self {
        Self {
            kind,
            label,
            modifiers: ViewModifier::default(),
            child: Box::new(move |id| child.into_node(id)),
        }
    }
}

impl View for WrapperView {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let child = (self.child)(next_id);
        ViewNode {
            id,
            kind: self.kind.into(),
            label: self.label.map(Into::into),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: vec![child],
        }
    }
}

/// Observes appear/disappear and size changes of `child`, reporting under `name`.
pub fn sensor(name: impl Into<String>, child: impl View + 'static) -> WrapperView {
    WrapperView::new("Sensor", Some(name.into()), child)
}

/// Blocks pointer events from reaching widgets underneath `child` (modal/overlay barrier).
pub fn opaque(child: impl View + 'static) -> WrapperView {
    WrapperView::new("Opaque", None, child)
}

/// Pins `child` to the top of its scroll container while its section is visible.
pub fn sticky(child: impl View + 'static) -> WrapperView {
    WrapperView::new("Sticky", None, child)
}

/// Overrides the theme for the `child` subtree (`"dark"` or `"light"`).
pub fn themer(dark: bool, child: impl View + 'static) -> WrapperView {
    let name = if dark { "dark" } else { "light" };
    WrapperView::new("Themer", Some(name.into()), child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Text;

    #[test]
    fn wrappers_tag_kind_wrap_one_child_and_allocate_unique_ids() {
        let mut id = 1;
        let node =
            sensor("hero", sticky(opaque(themer(false, Text::new("hi"))))).into_node(&mut id);
        assert_eq!(node.kind, "Sensor");
        assert_eq!(node.label.as_deref(), Some("hero"));
        let sticky_n = &node.children[0];
        assert_eq!(sticky_n.kind, "Sticky");
        let opaque_n = &sticky_n.children[0];
        assert_eq!(opaque_n.kind, "Opaque");
        let themer_n = &opaque_n.children[0];
        assert_eq!(
            (themer_n.kind.as_str(), themer_n.label.as_deref()),
            ("Themer", Some("light"))
        );
        assert_eq!(themer_n.children[0].kind, "Text");
        assert_eq!(id, 6);
    }
}
