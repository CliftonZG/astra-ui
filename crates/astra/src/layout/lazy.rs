//! Virtualized keyed list containers (`LazyColumn`, `LazyRow`) with bounded materialization,
//! pinned rows, and top-key scroll anchoring.

pub mod column;
mod meta;
pub mod row;

pub use column::{lazy_column, LazyColumn};
pub use meta::LazyMeta;
pub use row::{lazy_row, LazyRow};

use astra_widgets::{View, ViewId, ViewNode};

fn renumber_view_node(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber_view_node(child, next_id);
    }
}

#[allow(dead_code)]
fn build_keyed_nodes<V: View>(
    indices: &[usize],
    key_at: impl Fn(usize) -> String,
    mut build_row: impl FnMut(usize) -> V,
) -> Vec<(usize, ViewNode)> {
    build_keyed_nodes_typed(indices, key_at, |_| None, |idx, _| build_row(idx))
}

fn build_keyed_nodes_typed<V: View>(
    indices: &[usize],
    key_at: impl Fn(usize) -> String,
    content_type_at: impl Fn(usize) -> Option<String>,
    mut build_row: impl FnMut(usize, Option<&str>) -> V,
) -> Vec<(usize, ViewNode)> {
    let mut temp_id = 10_000_u64;
    let mut built = Vec::with_capacity(indices.len());
    for &idx in indices {
        let content_type = content_type_at(idx);
        let mut node = build_row(idx, content_type.as_deref()).into_node(&mut temp_id);
        node.modifiers.key = Some(key_at(idx));
        node.modifiers.content_type = content_type;
        built.push((idx, node));
    }
    built
}

fn collect_indices(
    first: usize,
    visible: usize,
    overscan: usize,
    total_items: usize,
) -> Vec<usize> {
    let start = first.saturating_sub(overscan).min(total_items);
    let end = first
        .saturating_add(visible)
        .saturating_add(overscan)
        .min(total_items);
    (start..end).collect()
}
