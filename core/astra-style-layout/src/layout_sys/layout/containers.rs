use super::*;

impl LayoutTree {
    pub(super) fn layout_stack(
        &mut self,
        node: &LayoutNode,
        ctx: crate::flex_layout::FlexContext,
        padding: Edges,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        let child_constraints = Constraints {
            max_width: ctx.inner_max_w,
            max_height: ctx.inner_max_h,
        };
        let cx = ctx.origin_x + padding.left;
        let cy = ctx.origin_y + padding.top;
        let mut max_w = 0.0_f32;
        let mut max_h = 0.0_f32;
        let mut measured = Vec::with_capacity(node.children.len());
        let mut fill_children = Vec::new();
        let has_non_fill_child = node.children.iter().any(|&cid| {
            self.nodes.get(&cid).is_some_and(|c| {
                !(matches!(c.width, Length::Fill) && matches!(c.height, Length::Fill))
            })
        });
        for &child_id in &node.children {
            let is_full_fill = has_non_fill_child
                && self.nodes.get(&child_id).is_some_and(|c| {
                    matches!(c.width, Length::Fill) && matches!(c.height, Length::Fill)
                });
            if is_full_fill {
                fill_children.push(child_id);
                continue;
            }
            let (cw, ch) = self.layout_node(child_id, cx, cy, child_constraints, ctx.is_rtl, stats);
            max_w = max_w.max(cw);
            max_h = max_h.max(ch);
            measured.push((child_id, cw, ch));
        }
        if !fill_children.is_empty() {
            let fill_constraints = Constraints {
                max_width: if matches!(node.width, Length::Fill | Length::Px(_)) {
                    ctx.inner_max_w
                } else {
                    max_w
                },
                max_height: if matches!(node.height, Length::Fill | Length::Px(_)) {
                    ctx.inner_max_h
                } else {
                    max_h
                },
            };
            for child_id in fill_children {
                let (cw, ch) =
                    self.layout_node(child_id, cx, cy, fill_constraints, ctx.is_rtl, stats);
                measured.push((child_id, cw, ch));
            }
        }
        if node.justify_content != JustifyContent::Start
            || node.align_items != AlignItems::Start
            || ctx.is_rtl
        {
            let outer_w = clamp_opt(
                resolve_length(
                    node.width,
                    ctx.inner_max_w + padding.left + padding.right,
                    max_w + padding.left + padding.right,
                ),
                node.min_width,
                node.max_width,
            );
            let outer_h = clamp_opt(
                resolve_length(
                    node.height,
                    ctx.inner_max_h + padding.top + padding.bottom,
                    max_h + padding.top + padding.bottom,
                ),
                node.min_height,
                node.max_height,
            );
            let box_w = (outer_w - padding.left - padding.right).max(max_w);
            let box_h = (outer_h - padding.top - padding.bottom).max(max_h);
            for (child_id, cw, ch) in measured {
                let dx = match node.justify_content {
                    JustifyContent::Center => (box_w - cw) * 0.5,
                    JustifyContent::End => {
                        if ctx.is_rtl {
                            0.0
                        } else {
                            box_w - cw
                        }
                    }
                    _ if ctx.is_rtl => box_w - cw,
                    _ => 0.0,
                };
                let dy = match node.align_items {
                    AlignItems::Center => (box_h - ch) * 0.5,
                    AlignItems::End => box_h - ch,
                    _ => 0.0,
                };
                if dx.abs() > f32::EPSILON || dy.abs() > f32::EPSILON {
                    self.position_subtree(child_id, cx + dx, cy + dy);
                }
            }
        }
        (max_w, max_h)
    }

    pub(super) fn layout_grid(
        &mut self,
        node: &LayoutNode,
        ctx: crate::flex_layout::FlexContext,
        padding: Edges,
        stats: &mut LayoutStats,
    ) -> (f32, f32) {
        let cols = node.grid_columns.max(1);
        let total_gap = node.gap * (cols.saturating_sub(1) as f32);
        let cell_w = ((ctx.inner_max_w - total_gap) / cols as f32).max(0.0);
        let child_constraints = Constraints {
            max_width: cell_w,
            max_height: ctx.inner_max_h,
        };
        let mut row_y = ctx.origin_y + padding.top;
        let mut row_h = 0.0_f32;

        for (i, &child_id) in node.children.iter().enumerate() {
            let col = i % cols;
            if col == 0 && i > 0 {
                row_y += row_h + node.gap;
                row_h = 0.0;
            }
            let visual_col = if ctx.is_rtl { cols - 1 - col } else { col };
            let cx = ctx.origin_x + padding.left + visual_col as f32 * (cell_w + node.gap);
            let (_, ch) =
                self.layout_node(child_id, cx, row_y, child_constraints, ctx.is_rtl, stats);
            row_h = row_h.max(ch);
        }
        (
            ctx.inner_max_w,
            (row_y + row_h) - (ctx.origin_y + padding.top),
        )
    }
}
