//! Differential property tests proving incremental `LayoutTree::compute_layout` always
//! matches a brand-new fresh mount across random mutations, spacers, shrink, wrap, RTL,
//! relayout boundaries, grids, stacks, and constraint changes.

use astra_style_layout::{
    AlignItems, Constraints, Edges, FlexDirection, FlexWrap, JustifyContent, LayoutNode,
    LayoutTree, Length,
};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, max: usize) -> usize {
        (self.next() as usize) % max.max(1)
    }

    fn f32_between(&mut self, lo: f32, hi: f32) -> f32 {
        let t = (self.next() % 10_000) as f32 / 10_000.0;
        lo + (hi - lo) * t
    }

    fn bool(&mut self, pct: usize) -> bool {
        self.range(100) < pct
    }
}

#[derive(Clone)]
struct SpecNode {
    id: u64,
    kind: SpecKind,
    intrinsic: (f32, f32),
    width: Length,
    height: Length,
    flex_grow: f32,
    flex_shrink: f32,
    padding: Edges,
    margin: Edges,
    min_w: Option<f32>,
    max_w: Option<f32>,
    boundary: bool,
    children: Vec<SpecNode>,
}

#[derive(Clone, Copy)]
enum SpecKind {
    Flex {
        dir: FlexDirection,
        gap: f32,
        wrap: FlexWrap,
        align: AlignItems,
        justify: JustifyContent,
    },
    Stack,
    Grid {
        cols: usize,
        gap: f32,
    },
    Leaf,
}

impl SpecNode {
    fn to_layout(&self) -> LayoutNode {
        let mut n = match self.kind {
            SpecKind::Flex {
                dir,
                gap,
                wrap,
                align,
                justify,
            } => {
                let mut f = LayoutNode::flex(self.id, dir, gap);
                f.flex_wrap = wrap;
                f.align_items = align;
                f.justify_content = justify;
                f
            }
            SpecKind::Stack => LayoutNode::stack(self.id),
            SpecKind::Grid { cols, gap } => LayoutNode::grid(self.id, cols, gap),
            SpecKind::Leaf => LayoutNode::leaf(self.id, self.intrinsic.0, self.intrinsic.1),
        };
        n.width = self.width;
        n.height = self.height;
        n.flex_grow = self.flex_grow;
        n.flex_shrink = self.flex_shrink;
        n.padding = self.padding;
        n.margin = self.margin;
        n.min_width = self.min_w;
        n.max_width = self.max_w;
        n.is_relayout_boundary = self.boundary;
        n
    }

    fn mount_into(&self, tree: &mut LayoutTree) {
        tree.insert(self.to_layout());
        for c in &self.children {
            c.mount_into(tree);
            tree.attach_child(self.id, c.id);
        }
    }

    fn collect_ids(&self, out: &mut Vec<u64>) {
        out.push(self.id);
        for c in &self.children {
            c.collect_ids(out);
        }
    }
}

fn gen_node(rng: &mut Rng, next_id: &mut u64, depth: usize, max_depth: usize) -> SpecNode {
    let id = *next_id;
    *next_id += 1;
    let is_root = depth == 0;
    let kind = if is_root || (depth < max_depth && rng.bool(55)) {
        match rng.range(10) {
            0..=6 => {
                let dir = if rng.bool(55) {
                    FlexDirection::Row
                } else {
                    FlexDirection::Column
                };
                let wrap = if rng.bool(20) {
                    FlexWrap::Wrap
                } else {
                    FlexWrap::NoWrap
                };
                let align = match rng.range(4) {
                    0 => AlignItems::Start,
                    1 => AlignItems::Center,
                    2 => AlignItems::End,
                    _ => AlignItems::Stretch,
                };
                let justify = match rng.range(5) {
                    0 => JustifyContent::Start,
                    1 => JustifyContent::Center,
                    2 => JustifyContent::End,
                    3 => JustifyContent::SpaceBetween,
                    _ => JustifyContent::SpaceAround,
                };
                SpecKind::Flex {
                    dir,
                    gap: if rng.bool(65) { rng.f32_between(0.0, 10.0).round() } else { 0.0 },
                    wrap,
                    align,
                    justify,
                }
            }
            7..=8 => SpecKind::Stack,
            _ => SpecKind::Grid {
                cols: 1 + rng.range(3),
                gap: rng.f32_between(0.0, 8.0).round(),
            },
        }
    } else {
        SpecKind::Leaf
    };

    let children = match kind {
        SpecKind::Leaf => Vec::new(),
        _ => {
            let count = 1 + rng.range(4);
            (0..count)
                .map(|_| gen_node(rng, next_id, depth + 1, max_depth))
                .collect()
        }
    };

    let is_spacer = matches!(kind, SpecKind::Leaf) && rng.bool(18);
    let intrinsic = if is_spacer {
        (0.0, 0.0)
    } else if matches!(kind, SpecKind::Leaf) {
        (
            rng.f32_between(12.0, 140.0).round(),
            rng.f32_between(12.0, 48.0).round(),
        )
    } else {
        (0.0, 0.0)
    };

    let width = if is_root {
        Length::Fill
    } else if is_spacer {
        Length::Auto
    } else {
        match rng.range(6) {
            0..=3 => Length::Auto,
            4 => Length::Px(rng.f32_between(24.0, 220.0).round()),
            _ => Length::Fill,
        }
    };
    let height = if is_root {
        Length::Fill
    } else if is_spacer {
        Length::Auto
    } else {
        match rng.range(6) {
            0..=3 => Length::Auto,
            4 => Length::Px(rng.f32_between(16.0, 96.0).round()),
            _ => Length::Fill,
        }
    };

    let padding = if !matches!(kind, SpecKind::Leaf) && rng.bool(35) {
        Edges::all(rng.f32_between(2.0, 12.0).round())
    } else {
        Edges::default()
    };
    let margin = if !is_root && rng.bool(20) {
        Edges::all(rng.f32_between(1.0, 6.0).round())
    } else {
        Edges::default()
    };

    SpecNode {
        id,
        kind,
        intrinsic,
        width,
        height,
        flex_grow: if is_spacer || (!is_root && rng.bool(15)) {
            1.0
        } else {
            0.0
        },
        flex_shrink: if !is_root && !is_spacer && rng.bool(35) {
            1.0
        } else {
            0.0
        },
        padding,
        margin,
        min_w: (!is_root && rng.bool(15)).then(|| rng.f32_between(8.0, 32.0).round()),
        max_w: (!is_root && rng.bool(15)).then(|| rng.f32_between(60.0, 240.0).round()),
        boundary: !is_root && !matches!(kind, SpecKind::Leaf) && rng.bool(20),
        children,
    }
}

fn find_mut(node: &mut SpecNode, target: u64) -> Option<&mut SpecNode> {
    if node.id == target {
        return Some(node);
    }
    for c in &mut node.children {
        if let Some(found) = find_mut(c, target) {
            return Some(found);
        }
    }
    None
}

fn find_parent_mut(node: &mut SpecNode, child_id: u64) -> Option<&mut SpecNode> {
    if node.children.iter().any(|c| c.id == child_id) {
        return Some(node);
    }
    for c in &mut node.children {
        if let Some(found) = find_parent_mut(c, child_id) {
            return Some(found);
        }
    }
    None
}

fn assert_matches_fresh(
    seed: u64,
    step: usize,
    spec: &SpecNode,
    inc: &LayoutTree,
    constraints: Constraints,
    rtl: bool,
) {
    let mut fresh = LayoutTree::new();
    fresh.set_rtl(rtl);
    spec.mount_into(&mut fresh);
    fresh.compute_layout(spec.id, constraints);

    let mut ids = Vec::new();
    spec.collect_ids(&mut ids);
    for id in ids {
        let a = inc.rect(id).expect("incremental rect");
        let b = fresh.rect(id).expect("fresh rect");
        let diff = (a.x - b.x)
            .abs()
            .max((a.y - b.y).abs())
            .max((a.width - b.width).abs())
            .max((a.height - b.height).abs());
        assert!(
            diff <= 0.05,
            "seed={seed} step={step} node={id} rtl={rtl} constraints={constraints:?}\n  inc={a:?}\n  fresh={b:?}"
        );
    }
}

#[test]
fn incremental_layout_always_matches_fresh_mount_across_random_mutations() {
    for seed in 1_u64..=200 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).max(1));
        let mut next_id = 1_u64;
        let mut spec = gen_node(&mut rng, &mut next_id, 0, 3);
        let mut constraints = Constraints {
            max_width: rng.f32_between(180.0, 640.0).round(),
            max_height: rng.f32_between(120.0, 420.0).round(),
        };
        let mut rtl = rng.bool(25);

        let mut inc = LayoutTree::new();
        inc.set_rtl(rtl);
        spec.mount_into(&mut inc);
        inc.compute_layout(spec.id, constraints);
        assert_matches_fresh(seed, 0, &spec, &inc, constraints, rtl);

        for step in 1..=30 {
            let mut ids = Vec::new();
            spec.collect_ids(&mut ids);
            match rng.range(5) {
                0 | 1 => {
                    // Mutate a leaf's intrinsic size (grow or shrink).
                    let leaves: Vec<u64> = ids
                        .iter()
                        .copied()
                        .filter(|&id| {
                            find_mut(&mut spec, id)
                                .is_some_and(|n| matches!(n.kind, SpecKind::Leaf))
                        })
                        .collect();
                    if !leaves.is_empty() {
                        let target = leaves[rng.range(leaves.len())];
                        let w = rng.f32_between(0.0, 220.0).round();
                        let h = rng.f32_between(0.0, 64.0).round();
                        if let Some(n) = find_mut(&mut spec, target) {
                            n.intrinsic = (w, h);
                        }
                        inc.set_intrinsic_size(target, w, h);
                    }
                }
                2 => {
                    // Replace a node's layout properties via `update()`.
                    let root_id = spec.id;
                    let target = ids[1 + rng.range(ids.len().saturating_sub(1).max(1)) % ids.len()];
                    if let Some(n) = find_mut(&mut spec, target) {
                        if matches!(n.kind, SpecKind::Leaf) {
                            n.intrinsic = (
                                rng.f32_between(10.0, 200.0).round(),
                                rng.f32_between(10.0, 50.0).round(),
                            );
                        }
                        if target != root_id {
                            n.flex_shrink = if rng.bool(50) { 1.0 } else { 0.0 };
                        }
                        let updated = n.to_layout();
                        inc.update(updated);
                    }
                }
                3 => {
                    // Reorder a container's children.
                    let target = ids[rng.range(ids.len())];
                    if let Some(parent) = find_mut(&mut spec, target) {
                        if parent.children.len() >= 2 {
                            let a = rng.range(parent.children.len());
                            let b = rng.range(parent.children.len());
                            parent.children.swap(a, b);
                            let order: Vec<u64> = parent.children.iter().map(|c| c.id).collect();
                            inc.reorder_children(target, &order);
                        }
                    }
                }
                _ => {
                    // Resize viewport or flip RTL.
                    if rng.bool(75) {
                        constraints = Constraints {
                            max_width: rng.f32_between(160.0, 720.0).round(),
                            max_height: rng.f32_between(100.0, 480.0).round(),
                        };
                    } else {
                        rtl = !rtl;
                        inc.set_rtl(rtl);
                    }
                }
            }
            // Also occasionally remove a leaf child.
            if step == 12 && ids.len() > 4 {
                let candidate = ids[ids.len() - 1];
                if let Some(parent) = find_parent_mut(&mut spec, candidate) {
                    if parent.children.len() >= 2
                        && parent
                            .children
                            .iter()
                            .any(|c| c.id == candidate && matches!(c.kind, SpecKind::Leaf))
                    {
                        parent.children.retain(|c| c.id != candidate);
                        inc.remove(candidate);
                    }
                }
            }

            inc.compute_layout(spec.id, constraints);
            assert_matches_fresh(seed, step, &spec, &inc, constraints, rtl);
        }
    }
}
