use super::ViewExt;
use crate::controls::Text;
use crate::modifier_types::{FlowDirection, TextAlignMode};
use crate::semantics::SemanticsRoleTag;
use crate::view::{ViewModifier, WidgetTree};

/// Mounts a `Text` carrying every extended modifier, for the assertions below.
fn mounted_with_all_modifiers() -> WidgetTree {
    let mut tree = WidgetTree::new();
    tree.mount(
        Text::new("hello")
            .opacity(0.75)
            .margin(8.0)
            .margin_xy(12.0, 4.0)
            .aspect_ratio(16.0 / 9.0)
            .flex_shrink(0.5)
            .flex_basis(200.0)
            .flex_wrap()
            .mono()
            .font_family("JetBrains Mono")
            .line_height(1.5)
            .text_align(TextAlignMode::Center)
            .max_lines(2)
            .wrap(true)
            .ellipsis()
            .shadow(12.0, [0.0, 0.0, 0.0, 0.3])
            .pad_logical(10.0, 4.0, 6.0, 8.0)
            .rtl()
            .resource_key("mail.inbox")
            .resource_args([("count", "3")])
            .on_hover_id("hover_it")
            .on_right_click_id("ctx_menu")
            .on_double_click_id("open_item")
            .on_drag_id("drag_item")
            .cursor("pointer"),
    );
    tree
}

#[test]
fn extended_modifiers_populate_every_field() {
    let tree = mounted_with_all_modifiers();
    let m = &tree.root().unwrap().modifiers;
    assert_eq!(m.opacity, Some(0.75));
    assert_eq!(m.margin, Some([4.0, 12.0, 4.0, 12.0]));
    assert_eq!(m.aspect_ratio, Some(16.0 / 9.0));
    assert_eq!(m.flex_shrink, Some(0.5));
    assert_eq!(m.flex_basis, Some(200.0));
    assert!(m.flex_wrap);
    assert_eq!(m.font_family.as_deref(), Some("JetBrains Mono"));
    assert_eq!(m.line_height, Some(1.5));
    assert_eq!(m.text_align, Some(TextAlignMode::Center));
    assert_eq!(m.max_lines, Some(2));
    assert_eq!(m.wrap, Some(true));
    assert!(m.ellipsis);
    assert_eq!(m.shadow.unwrap().blur, 12.0);
    assert_eq!(m.padding_logical, Some([10.0, 4.0, 6.0, 8.0]));
    assert_eq!(m.layout_direction, Some(FlowDirection::Rtl));
    assert_eq!(m.resource_key.as_deref(), Some("mail.inbox"));
    assert_eq!(
        m.resource_args.as_deref(),
        Some(&[("count".to_string(), "3".to_string())][..])
    );
    assert_eq!(m.on_hover.as_deref(), Some("hover_it"));
    assert_eq!(m.on_right_click.as_deref(), Some("ctx_menu"));
    assert_eq!(m.on_double_click.as_deref(), Some("open_item"));
    assert_eq!(m.on_drag.as_deref(), Some("drag_item"));
    assert_eq!(m.cursor.as_deref(), Some("pointer"));
}

#[test]
fn conditional_when_if_some_and_erase_unify_branches() {
    let mut tree = WidgetTree::new();
    let accent = Some([0.2, 0.5, 1.0, 1.0]);
    tree.mount(
        Text::new("active")
            .when(true, |v| v.bold().ellipsis())
            .if_some(accent, |v, c| v.foreground(c))
            .erase(),
    );
    let m = &tree.root().unwrap().modifiers;
    assert!(m.ellipsis);
    assert_eq!(m.foreground, accent);

    let mut tree_false = WidgetTree::new();
    tree_false.mount(
        Text::new("inactive")
            .when(false, |v| v.bold().ellipsis())
            .if_some::<[f32; 4], _>(None, |v, c| v.foreground(c)),
    );
    let m2 = &tree_false.root().unwrap().modifiers;
    assert!(!m2.ellipsis);
    assert_eq!(m2.foreground, None);
}

#[test]
fn logical_padding_and_ltr_direction_resolve() {
    let mut tree2 = WidgetTree::new();
    tree2.mount(
        Text::new("code")
            .mono()
            .margin(6.0)
            .pad_start(14.0)
            .pad_end(4.0)
            .ltr(),
    );
    let m2 = &tree2.root().unwrap().modifiers;
    assert_eq!(m2.font_family.as_deref(), Some("monospace"));
    assert_eq!(m2.margin, Some([6.0, 6.0, 6.0, 6.0]));
    assert_eq!(m2.padding_logical, Some([14.0, 0.0, 4.0, 0.0]));
    assert_eq!(m2.layout_direction, Some(FlowDirection::Ltr));
}

#[test]
fn modifiers_roundtrip_serde_and_accept_legacy_defaults() {
    let tree = mounted_with_all_modifiers();
    let m = &tree.root().unwrap().modifiers;

    let json = serde_json::to_string(m).unwrap();
    let decoded: ViewModifier = serde_json::from_str(&json).unwrap();
    assert_eq!(&decoded, m);

    let legacy = r#"{"padding":4.0,"font_size":null,"font_weight":null,"width_fill":false,"alignment":null,"style_class":null,"button_style":null,"corner_radius":null,"on_click":null}"#;
    let from_legacy: ViewModifier = serde_json::from_str(legacy).unwrap();
    assert_eq!(from_legacy.padding, Some(4.0));
    assert_eq!(from_legacy.opacity, None);
    assert_eq!(from_legacy.margin, None);
    assert!(!from_legacy.flex_wrap);
    assert!(!from_legacy.ellipsis);
    assert_eq!(from_legacy.cursor, None);
    assert_eq!(from_legacy.shadow, None);
    assert_eq!(from_legacy.padding_logical, None);
    assert_eq!(from_legacy.layout_direction, None);
    assert_eq!(from_legacy.resource_key, None);
    assert_eq!(from_legacy.resource_args, None);
}

#[test]
fn accessibility_modifiers_write_expected_fields() {
    let mut tree = WidgetTree::new();
    tree.mount(
        Text::new("Toggle")
            .role(SemanticsRoleTag::Button)
            .a11y_label("Toggle grid view")
            .selected(true)
            .disabled(true),
    );
    let m = &tree.root().unwrap().modifiers;
    assert_eq!(m.role, Some(SemanticsRoleTag::Button));
    assert_eq!(m.a11y_label.as_deref(), Some("Toggle grid view"));
    assert_eq!(m.selected, Some(true));
    assert_eq!(m.enabled, Some(false));

    // `.enabled(false)` mirrors `.disabled(true)`; `.enabled(true)` is the explicit opposite.
    let mut tree = WidgetTree::new();
    tree.mount(Text::new("A").enabled(false));
    assert_eq!(tree.root().unwrap().modifiers.enabled, Some(false));

    let mut tree = WidgetTree::new();
    tree.mount(Text::new("B").enabled(true));
    assert_eq!(tree.root().unwrap().modifiers.enabled, Some(true));
}

#[test]
fn accessibility_fields_default_none_and_roundtrip_serde() {
    let m = ViewModifier::default();
    assert_eq!(m.role, None);
    assert_eq!(m.a11y_label, None);
    assert_eq!(m.selected, None);
    assert_eq!(m.enabled, None);

    let mut tree = WidgetTree::new();
    tree.mount(
        Text::new("X")
            .role(SemanticsRoleTag::Link)
            .selected(false)
            .disabled(false),
    );
    let populated = tree.root().unwrap().modifiers.clone();
    let json = serde_json::to_string(&populated).unwrap();
    let decoded: ViewModifier = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, populated);
    assert_eq!(decoded.role, Some(SemanticsRoleTag::Link));
    assert_eq!(decoded.enabled, Some(true));
}
