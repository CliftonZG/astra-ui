//! Two-pass Flexbox layout solver supporting `flex_grow`, `flex_shrink`, `flex_basis`,
//! `margin`, `flex_wrap`, `justify_content`, `align_items`, and subtree coordinate shifting.

use crate::layout::{
    clamp_opt, AlignItems, Constraints, FlexDirection, FlexWrap, JustifyContent, LayoutNode,
    LayoutStats, LayoutTree,
};

#[derive(Clone, Copy)]
pub(crate) struct FlexContext {
    pub origin_x: f32,
    pub origin_y: f32,
    pub inner_max_w: f32,
    pub inner_max_h: f32,
    pub is_rtl: bool,
}

#[derive(Clone, Copy)]
struct LineItem {
    id: u64,
    main: f32,
    cross: f32,
    grow: f32,
    shrink: f32,
    min_main: f32,
    margin_main_start: f32,
    margin_main_end: f32,
    margin_cross_start: f32,
    margin_cross_end: f32,
}

impl LineItem {
    fn outer_main(&self) -> f32 {
        self.main + self.margin_main_start + self.margin_main_end
    }

    fn outer_cross(&self) -> f32 {
        self.cross + self.margin_cross_start + self.margin_cross_end
    }

    fn margin_cross(&self) -> f32 {
        self.margin_cross_start + self.margin_cross_end
    }
}

/// Pass 1 of flex layout: measure each child, apply its `flex_basis`, and partition the children
/// into flex lines, wrapping onto a new line when `FlexWrap::Wrap` and the running main-axis
/// extent would overflow `main_max`.
fn build_flex_lines(
    tree: &mut LayoutTree,
    node: &LayoutNode,
    ctx: FlexContext,
    stats: &mut LayoutStats,
    is_row: bool,
    main_max: f32,
    cross_max: f32,
) -> Vec<Vec<LineItem>> {
    let mut lines: Vec<Vec<LineItem>> = Vec::new();
    let mut current: Vec<LineItem> = Vec::new();
    let mut used_main = 0.0_f32;
    let defer_fill_width = !is_row
        && node.flex_wrap == FlexWrap::NoWrap
        && matches!(node.width, crate::tokens::Length::Auto)
        && node.children.iter().any(|&cid| !tree.is_fill_width(cid))
        && node.children.iter().any(|&cid| tree.is_fill_width(cid));
    let mut deferred_indices: Vec<(usize, u64)> = Vec::new();
    let mut non_fill_cross_max = 0.0_f32;

    for (idx, &child_id) in node.children.iter().enumerate() {
        if defer_fill_width && tree.is_fill_width(child_id) {
            deferred_indices.push((idx, child_id));
            current.push(LineItem {
                id: child_id,
                main: 0.0,
                cross: 0.0,
                grow: 0.0,
                shrink: 0.0,
                min_main: 0.0,
                margin_main_start: 0.0,
                margin_main_end: 0.0,
                margin_cross_start: 0.0,
                margin_cross_end: 0.0,
            });
            continue;
        }
        let meta = tree.child_flex_meta(child_id, is_row);
        let gap_before = if current.is_empty() { 0.0 } else { node.gap };
        // Bound NoWrap children to remaining main-axis space so fill/grow siblings do not overflow.
        let remaining_main =
            if node.flex_wrap == FlexWrap::NoWrap && meta.grow > 0.0 && main_max.is_finite() {
                (main_max - used_main - gap_before).max(0.0)
            } else {
                main_max
            };
        let child_constraints = if is_row {
            Constraints {
                max_width: (remaining_main - meta.margin.left - meta.margin.right).max(0.0),
                max_height: (ctx.inner_max_h - meta.margin.top - meta.margin.bottom).max(0.0),
            }
        } else {
            Constraints {
                max_width: (ctx.inner_max_w - meta.margin.left - meta.margin.right).max(0.0),
                max_height: (remaining_main - meta.margin.top - meta.margin.bottom).max(0.0),
            }
        };
        let (cw, ch) =
            tree.layout_node_at(child_id, 0.0, 0.0, child_constraints, ctx.is_rtl, stats);
        let (mut main, cross) = if is_row { (cw, ch) } else { (ch, cw) };
        if defer_fill_width {
            non_fill_cross_max = non_fill_cross_max.max(cw + meta.margin.left + meta.margin.right);
        }
        let (margin_main_start, margin_main_end, margin_cross_start, margin_cross_end) =
            if is_row && ctx.is_rtl {
                (
                    meta.margin.right,
                    meta.margin.left,
                    meta.margin.top,
                    meta.margin.bottom,
                )
            } else if is_row {
                (
                    meta.margin.left,
                    meta.margin.right,
                    meta.margin.top,
                    meta.margin.bottom,
                )
            } else {
                (
                    meta.margin.top,
                    meta.margin.bottom,
                    meta.margin.left,
                    meta.margin.right,
                )
            };

        if let Some(basis) = meta.basis {
            let basis_main = clamp_opt(basis.max(0.0), Some(meta.min_main), meta.max_main);
            if (basis_main - main).abs() > f32::EPSILON {
                main = basis_main;
                let avail_cross = (cross_max - margin_cross_start - margin_cross_end).max(0.0);
                let c = main_cross_constraints(is_row, main, avail_cross);
                tree.force_child_main_extent(child_id, is_row, main, c, stats);
            }
        }

        let item = LineItem {
            id: child_id,
            main,
            cross,
            grow: meta.grow,
            shrink: meta.shrink,
            min_main: meta.min_main,
            margin_main_start,
            margin_main_end,
            margin_cross_start,
            margin_cross_end,
        };
        let outer_main = item.outer_main();
        let gap_before = if current.is_empty() { 0.0 } else { node.gap };
        if node.flex_wrap == FlexWrap::Wrap
            && !current.is_empty()
            && used_main + gap_before + outer_main > main_max
        {
            lines.push(std::mem::take(&mut current));
            used_main = 0.0;
        }
        let gap = if current.is_empty() { 0.0 } else { node.gap };
        used_main += gap + outer_main;
        current.push(item);
        let _ = idx;
    }
    if defer_fill_width {
        for (slot_idx, child_id) in deferred_indices {
            let meta = tree.child_flex_meta(child_id, false);
            let child_constraints = Constraints {
                max_width: (non_fill_cross_max - meta.margin.left - meta.margin.right).max(0.0),
                max_height: (main_max - meta.margin.top - meta.margin.bottom).max(0.0),
            };
            let (cw, ch) =
                tree.layout_node_at(child_id, 0.0, 0.0, child_constraints, ctx.is_rtl, stats);
            current[slot_idx] = LineItem {
                id: child_id,
                main: ch,
                cross: cw,
                grow: meta.grow,
                shrink: meta.shrink,
                min_main: meta.min_main,
                margin_main_start: meta.margin.top,
                margin_main_end: meta.margin.bottom,
                margin_cross_start: meta.margin.left,
                margin_cross_end: meta.margin.right,
            };
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

pub(crate) fn solve_flex(
    tree: &mut LayoutTree,
    node: &LayoutNode,
    ctx: FlexContext,
    stats: &mut LayoutStats,
) -> (f32, f32) {
    let is_row = node.direction == FlexDirection::Row;
    let main_max = if is_row {
        ctx.inner_max_w
    } else {
        ctx.inner_max_h
    };
    let cross_max = if is_row {
        ctx.inner_max_h
    } else {
        ctx.inner_max_w
    };

    // Pass 1: measure children, apply flex_basis, and partition into flex lines when wrapping.
    let lines = build_flex_lines(tree, node, ctx, stats, is_row, main_max, cross_max);

    // Pass 2: distribute flex_grow/flex_shrink, justify main axis, align cross axis per line.
    let padding = node.resolved_padding(ctx.is_rtl);
    let start_x = ctx.origin_x + padding.left;
    let start_y = ctx.origin_y + padding.top;
    let mut line_cross_cursor = 0.0_f32;
    let mut content_main = 0.0_f32;
    let single_line = lines.len() == 1;

    for mut line in lines {
        let gaps_total = node.gap * line.len().saturating_sub(1) as f32;
        let base_main: f32 = line.iter().map(LineItem::outer_main).sum::<f32>() + gaps_total;
        let free_main = (main_max - base_main).max(0.0);
        let total_grow: f32 = line.iter().map(|it| it.grow.max(0.0)).sum();

        // Distribute free space across flex_grow children.
        if total_grow > 0.0 && free_main > 0.0 {
            for item in &mut line {
                if item.grow > 0.0 {
                    let extra = free_main * (item.grow / total_grow);
                    item.main += extra;
                    let avail_cross = (cross_max - item.margin_cross()).max(0.0);
                    let c = main_cross_constraints(is_row, item.main, avail_cross);
                    tree.force_child_main_extent(item.id, is_row, item.main, c, stats);
                }
            }
        } else if node.flex_wrap == FlexWrap::NoWrap && base_main > main_max {
            shrink_line(
                &mut line,
                base_main - main_max,
                is_row,
                cross_max,
                tree,
                stats,
            );
        }

        let final_main: f32 = line.iter().map(LineItem::outer_main).sum::<f32>() + gaps_total;
        let line_cross = line
            .iter()
            .map(LineItem::outer_cross)
            .fold(0.0_f32, f32::max);
        let has_explicit_cross = match if is_row { node.height } else { node.width } {
            crate::tokens::Length::Px(_)
            | crate::tokens::Length::Percent(_)
            | crate::tokens::Length::Fill => true,
            crate::tokens::Length::Auto => false,
        };
        let target_cross =
            if single_line && (node.align_items == AlignItems::Stretch || has_explicit_cross) {
                cross_max.max(line_cross)
            } else {
                line_cross
            };
        let leftover = (main_max - final_main).max(0.0);

        let (mut main_cursor, extra_gap) = match node.justify_content {
            JustifyContent::Start => (0.0, 0.0),
            JustifyContent::Center => (leftover * 0.5, 0.0),
            JustifyContent::End => (leftover, 0.0),
            JustifyContent::SpaceBetween if line.len() > 1 => {
                (0.0, leftover / (line.len() - 1) as f32)
            }
            JustifyContent::SpaceBetween => (0.0, 0.0),
            JustifyContent::SpaceAround if !line.is_empty() => {
                let slot = leftover / line.len() as f32;
                (slot * 0.5, slot)
            }
            JustifyContent::SpaceAround => (0.0, 0.0),
        };

        for (i, item) in line.iter().enumerate() {
            let (cross_offset, final_cross) = match node.align_items {
                AlignItems::Start if !is_row && ctx.is_rtl => (
                    target_cross - item.cross - item.margin_cross_end,
                    item.cross,
                ),
                AlignItems::Start => (item.margin_cross_start, item.cross),
                AlignItems::Center => (
                    (target_cross - item.outer_cross()) * 0.5 + item.margin_cross_start,
                    item.cross,
                ),
                AlignItems::End if !is_row && ctx.is_rtl => (item.margin_cross_start, item.cross),
                AlignItems::End => (
                    target_cross - item.cross - item.margin_cross_end,
                    item.cross,
                ),
                AlignItems::Stretch => (
                    item.margin_cross_start,
                    (target_cross - item.margin_cross()).max(0.0),
                ),
            };
            let main_pos = main_cursor + item.margin_main_start;
            let (tx, ty) = if is_row && ctx.is_rtl {
                (
                    start_x + (main_max - main_pos - item.main),
                    start_y + line_cross_cursor + cross_offset,
                )
            } else if is_row {
                (
                    start_x + main_pos,
                    start_y + line_cross_cursor + cross_offset,
                )
            } else {
                (
                    start_x + line_cross_cursor + cross_offset,
                    start_y + main_pos,
                )
            };
            tree.position_subtree(item.id, tx, ty);
            if node.align_items == AlignItems::Stretch
                && (final_cross - item.cross).abs() > f32::EPSILON
            {
                tree.set_child_cross_extent(item.id, is_row, final_cross);
            }
            let gap = if i + 1 < line.len() {
                node.gap + extra_gap
            } else {
                0.0
            };
            main_cursor += item.outer_main() + gap;
        }

        content_main = content_main.max(final_main);
        line_cross_cursor += target_cross + node.gap;
    }

    // Remove trailing line gap added after the final line.
    if line_cross_cursor > 0.0 {
        line_cross_cursor = (line_cross_cursor - node.gap).max(0.0);
    }

    if is_row {
        (content_main, line_cross_cursor)
    } else {
        (line_cross_cursor, content_main)
    }
}

fn main_cross_constraints(is_row: bool, main: f32, cross: f32) -> Constraints {
    if is_row {
        Constraints {
            max_width: main,
            max_height: cross,
        }
    } else {
        Constraints {
            max_width: cross,
            max_height: main,
        }
    }
}

fn shrink_line(
    line: &mut [LineItem],
    overflow: f32,
    is_row: bool,
    cross_max: f32,
    tree: &mut LayoutTree,
    stats: &mut LayoutStats,
) {
    let total_shrink: f32 = line.iter().map(|it| it.shrink.max(0.0)).sum();
    if total_shrink <= 0.0 || overflow <= 0.0 {
        return;
    }

    let original_mains: Vec<f32> = line.iter().map(|it| it.main).collect();
    let mut remaining = overflow;
    while remaining > 1e-4 {
        let active_shrink: f32 = line
            .iter()
            .filter(|it| it.shrink > 0.0 && it.main > it.min_main + 1e-4)
            .map(|it| it.shrink)
            .sum();
        if active_shrink <= 0.0 {
            break;
        }
        let mut shrunk_round = 0.0_f32;
        for item in line.iter_mut() {
            if item.shrink > 0.0 && item.main > item.min_main + 1e-4 {
                let share = remaining * (item.shrink / active_shrink);
                let next_main = (item.main - share).max(item.min_main);
                shrunk_round += item.main - next_main;
                item.main = next_main;
            }
        }
        remaining -= shrunk_round;
        if shrunk_round <= 1e-4 {
            break;
        }
    }

    for (item, orig_main) in line.iter().zip(original_mains) {
        if (item.main - orig_main).abs() > f32::EPSILON {
            let avail_cross = (cross_max - item.margin_cross()).max(0.0);
            let c = main_cross_constraints(is_row, item.main, avail_cross);
            tree.force_child_main_extent(item.id, is_row, item.main, c, stats);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::LayoutNode;
    use crate::tokens::{Edges, Length};

    #[test]
    fn spacer_and_flex_grow_push_trailing_child_to_end() {
        let mut tree = LayoutTree::new();
        let mut root = LayoutNode::flex(1, FlexDirection::Row, 8.0);
        root.width = Length::Fill;
        tree.insert(root);
        tree.insert(LayoutNode::leaf(2, 60.0, 30.0));
        tree.insert(LayoutNode::spacer(3));
        tree.insert(LayoutNode::leaf(4, 80.0, 30.0));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);
        tree.attach_child(1, 4);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 400.0,
                max_height: 100.0,
            },
        );
        assert_eq!(tree.rect(2).unwrap().x, 0.0);
        assert_eq!(tree.rect(3).unwrap().width, 244.0); // 400 - 60 - 80 - 16
        assert_eq!(tree.rect(4).unwrap().x, 320.0); // 400 - 80
    }

    #[test]
    fn justify_center_align_center_and_stretch() {
        let mut tree = LayoutTree::new();
        let root = LayoutNode::flex(1, FlexDirection::Row, 10.0)
            .with_justify(JustifyContent::Center)
            .with_align_items(AlignItems::Center);
        tree.insert(root);
        tree.insert(LayoutNode::leaf(2, 40.0, 20.0));
        tree.insert(LayoutNode::leaf(3, 50.0, 60.0));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 300.0,
                max_height: 100.0,
            },
        );
        // Total main = 40 + 10 + 50 = 100, leftover = 200 -> start = 100.
        assert_eq!(tree.rect(2).unwrap().x, 100.0);
        // Cross height = 60, child 2 height = 20 -> centered y = 20.
        assert_eq!(tree.rect(2).unwrap().y, 20.0);
        assert_eq!(tree.rect(3).unwrap().x, 150.0);
    }

    #[test]
    fn stack_respects_justify_and_align_centering() {
        let mut tree = LayoutTree::new();
        let mut box_node = LayoutNode::stack(1)
            .with_justify(JustifyContent::Center)
            .with_align_items(AlignItems::Center);
        box_node.width = Length::Px(100.0);
        box_node.height = Length::Px(60.0);
        tree.insert(box_node);
        tree.insert(LayoutNode::leaf(2, 20.0, 16.0));
        tree.attach_child(1, 2);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 200.0,
                max_height: 200.0,
            },
        );
        let r = tree.rect(2).unwrap();
        assert_eq!((r.x, r.y), (40.0, 22.0));
    }

    #[test]
    fn row_with_explicit_height_centers_shorter_child_vertically() {
        let mut tree = LayoutTree::new();
        let mut row =
            LayoutNode::flex(1, FlexDirection::Row, 0.0).with_align_items(AlignItems::Center);
        row.width = Length::Px(40.0);
        row.height = Length::Px(36.0);
        tree.insert(row);
        tree.insert(LayoutNode::leaf(2, 2.5, 24.0));
        tree.insert(LayoutNode::spacer(3));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 100.0,
                max_height: 100.0,
            },
        );
        let bar = tree.rect(2).unwrap();
        assert_eq!((bar.x, bar.y), (0.0, 6.0));
    }

    #[test]
    fn flex_wrap_breaks_children_onto_second_line() {
        let mut tree = LayoutTree::new();
        let root = LayoutNode::flex(1, FlexDirection::Row, 10.0).with_flex_wrap(FlexWrap::Wrap);
        tree.insert(root);
        tree.insert(LayoutNode::leaf(2, 100.0, 30.0));
        tree.insert(LayoutNode::leaf(3, 100.0, 30.0));
        tree.insert(LayoutNode::leaf(4, 100.0, 30.0));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);
        tree.attach_child(1, 4);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 240.0,
                max_height: 200.0,
            },
        );
        assert_eq!(tree.rect(2).unwrap().y, 0.0);
        assert_eq!(tree.rect(3).unwrap().x, 110.0);
        assert_eq!(tree.rect(3).unwrap().y, 0.0);
        assert_eq!(tree.rect(4).unwrap().x, 0.0);
        assert_eq!(tree.rect(4).unwrap().y, 40.0);
    }

    #[test]
    fn min_and_max_size_constraints_clamp_resolved_rect() {
        let mut tree = LayoutTree::new();
        let leaf = LayoutNode::leaf(1, 20.0, 10.0)
            .with_min_size(80.0, 40.0)
            .with_max_size(120.0, 50.0);
        tree.insert(leaf);
        tree.compute_layout(
            1,
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        let r = tree.rect(1).unwrap();
        assert_eq!((r.width, r.height), (80.0, 40.0));

        let big = LayoutNode::leaf(2, 500.0, 300.0).with_max_size(120.0, 50.0);
        tree.insert(big);
        tree.compute_layout(
            2,
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );
        let r2 = tree.rect(2).unwrap();
        assert_eq!((r2.width, r2.height), (120.0, 50.0));
    }

    #[test]
    fn flex_shrink_reduces_overflowing_children_proportionally_with_min_floor() {
        let mut tree = LayoutTree::new();
        tree.insert(LayoutNode::flex(1, FlexDirection::Row, 0.0));
        tree.insert(
            LayoutNode::leaf(2, 200.0, 30.0)
                .with_flex_shrink(1.0)
                .with_min_size(150.0, 0.0),
        );
        tree.insert(LayoutNode::leaf(3, 200.0, 30.0).with_flex_shrink(1.0));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);

        // Total base = 400, max = 260 -> overflow = 140.
        // Child 2 hits min_width=150 (shrinks 50), Child 3 absorbs remaining 90 -> 110.
        tree.compute_layout(
            1,
            Constraints {
                max_width: 260.0,
                max_height: 100.0,
            },
        );
        let r2 = tree.rect(2).unwrap();
        let r3 = tree.rect(3).unwrap();
        assert!((r2.width - 150.0).abs() < 1e-3);
        assert!((r3.width - 110.0).abs() < 1e-3);
        assert!((r3.x - 150.0).abs() < 1e-3);
    }

    #[test]
    fn flex_basis_overrides_measured_main_size_and_combines_with_grow() {
        let mut tree = LayoutTree::new();
        let mut root = LayoutNode::flex(1, FlexDirection::Row, 0.0);
        root.width = Length::Fill;
        tree.insert(root);
        tree.insert(LayoutNode::leaf(2, 20.0, 30.0).with_flex_basis(100.0));
        tree.insert(
            LayoutNode::leaf(3, 20.0, 30.0)
                .with_flex_basis(50.0)
                .with_flex_grow(1.0),
        );
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 300.0,
                max_height: 100.0,
            },
        );
        assert_eq!(tree.rect(2).unwrap().width, 100.0);
        assert_eq!(tree.rect(3).unwrap().x, 100.0);
        assert_eq!(tree.rect(3).unwrap().width, 200.0);
    }

    #[test]
    fn margin_reserves_outer_space_in_flex_placement_and_container_sizing() {
        let mut tree = LayoutTree::new();
        tree.insert(LayoutNode::flex(1, FlexDirection::Row, 0.0));
        tree.insert(LayoutNode::leaf(2, 50.0, 20.0).with_margin(Edges {
            top: 4.0,
            right: 10.0,
            bottom: 6.0,
            left: 8.0,
        }));
        tree.insert(LayoutNode::leaf(3, 40.0, 30.0).with_margin(Edges::all(5.0)));
        tree.attach_child(1, 2);
        tree.attach_child(1, 3);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 400.0,
                max_height: 200.0,
            },
        );
        let r1 = tree.rect(1).unwrap();
        let r2 = tree.rect(2).unwrap();
        let r3 = tree.rect(3).unwrap();
        assert_eq!((r2.x, r2.y, r2.width, r2.height), (8.0, 4.0, 50.0, 20.0));
        assert_eq!((r3.x, r3.y, r3.width, r3.height), (73.0, 5.0, 40.0, 30.0));
        assert_eq!((r1.width, r1.height), (118.0, 40.0));
    }

    #[test]
    fn aspect_ratio_derives_missing_axis_for_both_width_and_height() {
        let mut tree = LayoutTree::new();
        let mut wide = LayoutNode::leaf(1, 0.0, 0.0).with_aspect_ratio(16.0 / 9.0);
        wide.width = Length::Px(320.0);
        tree.insert(wide);

        let tall = LayoutNode::leaf(2, 0.0, 100.0).with_aspect_ratio(0.5);
        tree.insert(tall);

        tree.compute_layout(
            1,
            Constraints {
                max_width: 800.0,
                max_height: 600.0,
            },
        );
        tree.compute_layout(
            2,
            Constraints {
                max_width: 800.0,
                max_height: 600.0,
            },
        );

        let r1 = tree.rect(1).unwrap();
        let r2 = tree.rect(2).unwrap();
        assert!((r1.width - 320.0).abs() < 1e-3);
        assert!((r1.height - 180.0).abs() < 1e-3);
        assert!((r2.width - 50.0).abs() < 1e-3);
        assert!((r2.height - 100.0).abs() < 1e-3);
    }

    #[test]
    fn fill_width_inside_auto_column_in_row_does_not_inflate_to_window_width() {
        let mut tree = LayoutTree::new();
        let mut row = LayoutNode::flex(1, FlexDirection::Row, 10.0);
        row.width = Length::Fill;
        row.children = vec![2, 5];
        tree.insert(row);

        // Auto-width left column containing a 120px label + a fill_width divider.
        let mut col = LayoutNode::flex(2, FlexDirection::Column, 4.0);
        col.children = vec![3, 4];
        tree.insert(col);
        tree.insert(LayoutNode::leaf(3, 120.0, 20.0));
        let mut divider = LayoutNode::leaf(4, 0.0, 1.0);
        divider.width = Length::Fill;
        tree.insert(divider);

        // Right sibling must remain on-screen next to the 120px column.
        tree.insert(LayoutNode::leaf(5, 80.0, 40.0));

        tree.compute_layout(
            1,
            Constraints {
                max_width: 800.0,
                max_height: 600.0,
            },
        );
        let col_r = tree.rect(2).unwrap();
        let div_r = tree.rect(4).unwrap();
        let right_r = tree.rect(5).unwrap();
        assert_eq!(col_r.width, 120.0);
        assert_eq!(div_r.width, 120.0);
        assert_eq!(right_r.x, 130.0);
        assert_eq!(right_r.width, 80.0);
    }
}
