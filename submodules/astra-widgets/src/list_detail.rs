//! Responsive navigation: keep both columns only when their minimum widths fit.
use crate::{HStack, View, ViewExt};

#[derive(Clone, Copy, Debug)]
pub struct ListDetail {
    pub min_list: f32,
    pub preferred_list: f32,
    pub min_detail: f32,
    pub gap: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListDetailLayout {
    List { width: f32 },
    Detail { width: f32 },
    Both { list: f32, detail: f32, gap: f32 },
}

impl ListDetail {
    /// `detail_open` controls navigation on compact surfaces only.
    pub fn layout(self, width: f32, detail_open: bool) -> ListDetailLayout {
        let gap = self.gap.max(0.);
        let min_list = self.min_list.max(0.);
        let width = width.max(0.);
        let max_list = width - gap - self.min_detail.max(0.);
        if max_list < min_list {
            return if detail_open {
                ListDetailLayout::Detail { width }
            } else {
                ListDetailLayout::List { width }
            };
        }
        let list = self.preferred_list.max(min_list).min(max_list);
        ListDetailLayout::Both {
            list,
            detail: width - list - gap,
            gap,
        }
    }
}

impl ListDetailLayout {
    /// Build only visible content. Each closure receives its available width.
    pub fn row<L: View + 'static, D: View + 'static>(
        self,
        height: f32,
        list_view: impl FnOnce(f32) -> L,
        detail_view: impl FnOnce(f32) -> D,
    ) -> impl View + 'static {
        let height = height.max(0.);
        let width = match self {
            Self::List { width } | Self::Detail { width } => width,
            Self::Both { list, detail, gap } => list + detail + gap,
        };
        match self {
            Self::List { .. } => HStack::new(0.).push(list_view(width).size(width, height)),
            Self::Detail { .. } => HStack::new(0.).push(detail_view(width).size(width, height)),
            Self::Both { list, detail, gap } => HStack::new(gap)
                .push(list_view(list).size(list, height))
                .push(detail_view(detail).size(detail, height)),
        }
        .size(width, height)
    }
}

#[test]
fn switches_at_the_minimum_and_skips_hidden_builders() {
    let panes = ListDetail {
        min_list: 200.,
        preferred_list: 280.,
        min_detail: 320.,
        gap: 8.,
    };
    assert_eq!(
        panes.layout(528., false),
        ListDetailLayout::Both {
            list: 200.,
            detail: 320.,
            gap: 8.
        }
    );
    assert_eq!(
        panes.layout(527., false),
        ListDetailLayout::List { width: 527. }
    );
    let compact = panes.layout(527., true);
    let row = compact.row(
        240.,
        |_| -> crate::Text { panic!("hidden list") },
        |width| {
            assert_eq!(width, 527.);
            crate::Text::new("Detail")
        },
    );
    let node = row.into_node(&mut 0);
    assert_eq!(node.children.len(), 1);
    assert_eq!(node.children[0].label.as_deref(), Some("Detail"));
}
