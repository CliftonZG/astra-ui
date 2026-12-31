//! Hybrid SwiftUI modifiers, focused CSS stylesheet cascade, and incremental Flexbox/Grid layout.
//!
//! # Example
//!
//! ```rust
//! use astra_style_layout::{
//!     Constraints, FlexDirection, LayoutNode, LayoutTree, StyleSheet,
//! };
//!
//! let mut tree = LayoutTree::new();
//! tree.insert(LayoutNode::flex(1, FlexDirection::Column, 8.0));
//! tree.insert(LayoutNode::leaf(2, 100.0, 40.0));
//! tree.attach_child(1, 2);
//!
//! let stats = tree.compute_layout(1, Constraints { max_width: 800.0, max_height: 600.0 });
//! assert_eq!(stats.recomputed, 2);
//!
//! let sheet = StyleSheet::parse_css(".primary { background: #2878e8; color: white; }");
//! assert_eq!(sheet.rules.len(), 1);
//! ```

pub mod layout_sys;
pub mod style_sys;

pub use layout_sys::{bidi_layout, css_grid, layout, responsive_grid};
pub(crate) use layout_sys::{flex_layout, layout_node};
pub use style_sys::{material3, style, tokens};

pub use bidi_layout::{mirror_rect_x, LogicalEdges};
pub use css_grid::{auto_fit_columns, resolve_grid_tracks, GridTrack};
pub use layout::{
    AlignItems, Constraints, DisplayMode, FlexDirection, FlexWrap, JustifyContent, LayoutNode,
    LayoutRect, LayoutStats, LayoutTree,
};
pub use material3::{
    Material3ColorScheme, Material3ControlStyle, ShapeMorph, ShapeScale, StateLayerRole,
    TonalPalette,
};
pub use responsive_grid::{GridTemplate, MediaQuery, ViewportEnv};
pub use style::{
    Alignment, ComputedStyle, Overflow, Style, StyleStats, StyleTree, TextOverflow, TextWrap,
};
pub use tokens::{
    Border, Color, Edges, FontWeight, Length, SelectorState, Shadow, StyleRule, StyleSheet,
    ThemeMode, ThemeTokens,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_layout_reuses_clean_sibling_subtree() {
        let mut tree = LayoutTree::new();
        tree.insert(LayoutNode::flex(1, FlexDirection::Row, 12.0));
        tree.insert(LayoutNode::flex(2, FlexDirection::Column, 4.0));
        tree.insert(LayoutNode::leaf(3, 120.0, 40.0));
        tree.insert(LayoutNode::flex(4, FlexDirection::Column, 4.0));
        tree.insert(LayoutNode::leaf(5, 200.0, 80.0));

        tree.attach_child(1, 2);
        tree.attach_child(2, 3);
        tree.attach_child(1, 4);
        tree.attach_child(4, 5);

        let constraints = Constraints {
            max_width: 1000.0,
            max_height: 600.0,
        };
        let first = tree.compute_layout(1, constraints);
        assert_eq!(first.recomputed, 5);

        tree.set_intrinsic_size(3, 150.0, 40.0);
        let second = tree.compute_layout(1, constraints);
        assert_eq!(second.recomputed, 3); // nodes 1, 2, 3
        assert_eq!(second.cached, 1); // sibling branch 4 reused cleanly
    }

    #[test]
    fn stylesheet_cascade_and_modifier_override_work() {
        let sheet = StyleSheet::parse_css(
            ".btn { background: #2878e8; color: white; border-radius: 10px; }
             .btn:hover { background: #1764ce; }",
        );
        let theme = ThemeTokens::dark();
        let inline = Style::new().padding(16.0);

        let hover = ComputedStyle::resolve(
            &theme,
            &sheet,
            &["btn".to_string()],
            SelectorState::Hover,
            &inline,
        );
        assert_eq!(hover.corner_radius, 10.0);
        assert_eq!(hover.padding.left, 16.0);
        assert_eq!(hover.background, Color::from_hex("#1764ce").unwrap());
    }

    #[test]
    fn relayout_boundary_isolates_subtree_from_root_and_siblings() {
        let mut tree = LayoutTree::new();
        tree.insert(LayoutNode::flex(1, FlexDirection::Row, 0.0));

        let mut sidebar = LayoutNode::flex(2, FlexDirection::Column, 4.0);
        sidebar.width = Length::Px(240.0);
        sidebar.height = Length::Px(600.0);
        tree.insert(sidebar);
        tree.insert(LayoutNode::leaf(3, 200.0, 30.0));

        let mut editor = LayoutNode::flex(4, FlexDirection::Column, 4.0);
        editor.width = Length::Px(760.0);
        editor.height = Length::Px(600.0);
        tree.insert(editor);
        tree.insert(LayoutNode::leaf(5, 400.0, 200.0));

        tree.attach_child(1, 2);
        tree.attach_child(2, 3);
        tree.attach_child(1, 4);
        tree.attach_child(4, 5);

        let constraints = Constraints {
            max_width: 1000.0,
            max_height: 600.0,
        };
        let first = tree.compute_layout(1, constraints);
        assert_eq!(first.recomputed, 5);

        tree.set_intrinsic_size(5, 500.0, 220.0);
        let second = tree.compute_layout(1, constraints);
        assert_eq!(second.recomputed, 2); // ONLY editor boundary (4) and leaf (5)
        assert_eq!(second.cached, 0); // root (1) and sidebar (2, 3) were never even visited
    }

    #[test]
    fn default_style_wraps_text_and_clips_overflow_while_allowing_opt_out() {
        let theme = ThemeTokens::dark();
        let sheet = StyleSheet::parse_css(
            ".badge { overflow: visible; white-space: nowrap; text-overflow: clip; }",
        );

        let default_style =
            ComputedStyle::resolve(&theme, &sheet, &[], SelectorState::Normal, &Style::new());
        assert_eq!(default_style.overflow, Overflow::Clip);
        assert_eq!(default_style.text_wrap, TextWrap::Word);
        assert_eq!(default_style.text_overflow, TextOverflow::Ellipsis);

        let badge = ComputedStyle::resolve(
            &theme,
            &sheet,
            &["badge".to_string()],
            SelectorState::Normal,
            &Style::new(),
        );
        assert_eq!(badge.overflow, Overflow::Visible);
        assert_eq!(badge.text_wrap, TextWrap::None);
        assert_eq!(badge.text_overflow, TextOverflow::Clip);

        let inline_override = ComputedStyle::resolve(
            &theme,
            &sheet,
            &["badge".to_string()],
            SelectorState::Normal,
            &Style::new().overflow(Overflow::Scroll).max_lines(2),
        );
        assert_eq!(inline_override.overflow, Overflow::Scroll);
        assert_eq!(inline_override.max_lines, Some(2));
    }

    #[test]
    fn fill_child_respects_parent_max_width_bound() {
        let mut tree = LayoutTree::new();
        let mut row = LayoutNode::flex(1, FlexDirection::Row, 0.0);
        row.width = Length::Px(1440.0);
        row.height = Length::Px(800.0);
        tree.insert(row);

        let col = LayoutNode::flex(2, FlexDirection::Column, 0.0)
            .with_flex_grow(1.0)
            .with_max_size(500.0, 800.0);
        tree.insert(col);

        let mut editor = LayoutNode::leaf(3, 0.0, 0.0).with_flex_grow(1.0);
        editor.width = Length::Fill;
        editor.height = Length::Auto;
        tree.insert(editor);

        tree.attach_child(1, 2);
        tree.attach_child(2, 3);
        tree.compute_layout(
            1,
            Constraints {
                max_width: 1440.0,
                max_height: 800.0,
            },
        );

        assert_eq!(tree.rect(2).unwrap().width, 500.0);
        assert_eq!(tree.rect(3).unwrap().width, 500.0);
    }

    #[test]
    fn compute_layout_sanitizes_nan_negative_and_infinite_constraints() {
        let mut tree = LayoutTree::new();
        let mut root = LayoutNode::flex(1, FlexDirection::Column, 0.0);
        root.width = Length::Fill;
        root.height = Length::Fill;
        tree.insert(root);

        for bad in [
            Constraints {
                max_width: f32::NAN,
                max_height: f32::NAN,
            },
            Constraints {
                max_width: -120.0,
                max_height: -40.0,
            },
            Constraints {
                max_width: f32::INFINITY,
                max_height: f32::NEG_INFINITY,
            },
        ] {
            tree.compute_layout(1, bad);
            let r = tree.rect(1).expect("root rect");
            assert!(
                r.width.is_finite() && r.width >= 0.0,
                "bad width for {bad:?}: {r:?}"
            );
            assert!(
                r.height.is_finite() && r.height >= 0.0,
                "bad height for {bad:?}: {r:?}"
            );
        }
    }

    #[test]
    fn spacer_shrinks_when_sibling_grows_on_incremental_relayout() {
        let mut tree = LayoutTree::new();
        let mut row = LayoutNode::flex(1, FlexDirection::Row, 6.0);
        row.width = Length::Px(220.0);
        row.height = Length::Px(18.0);
        tree.insert(row);
        tree.insert(LayoutNode::leaf(2, 60.0, 14.0));
        tree.insert(LayoutNode::spacer(3));
        tree.insert(LayoutNode::leaf(4, 80.0, 14.0));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);
        tree.attach_child(1, 4);

        let c = Constraints {
            max_width: 220.0,
            max_height: 18.0,
        };
        tree.compute_layout(1, c);
        let r4_initial = tree.rect(4).unwrap();
        assert!((r4_initial.x + r4_initial.width - 220.0).abs() < 0.1);

        // Grow trailing sibling; spacer must shrink so trailing edge stays pinned at 220.0.
        tree.set_intrinsic_size(4, 136.0, 14.0);
        tree.compute_layout(1, c);
        let r3 = tree.rect(3).unwrap();
        let r4 = tree.rect(4).unwrap();
        assert!((r3.width - 12.0).abs() < 0.1, "spacer stayed ratcheted: {r3:?}");
        assert!((r4.x + r4.width - 220.0).abs() < 0.1, "sibling overflowed row: {r4:?}");
    }
}
