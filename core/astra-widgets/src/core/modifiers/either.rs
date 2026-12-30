use crate::View;

/// Zero-allocation sum type unifying two concrete [`View`] branches without heap boxing or
/// calling `.erase()`.
pub enum EitherView<A, B> {
    Left(A),
    Right(B),
}

impl<A: View, B: View> View for EitherView<A, B> {
    fn into_node(self, next_id: &mut u64) -> crate::view::ViewNode {
        match self {
            Self::Left(a) => a.into_node(next_id),
            Self::Right(b) => b.into_node(next_id),
        }
    }
}

/// Lazily constructs and returns one of two heterogeneous [`View`] branches without `.erase()`.
///
/// Only the taken closure runs, so the unused branch allocates nothing.
pub fn either_view<A: View, B: View>(
    condition: bool,
    when_true: impl FnOnce() -> A,
    when_false: impl FnOnce() -> B,
) -> EitherView<A, B> {
    if condition {
        EitherView::Left(when_true())
    } else {
        EitherView::Right(when_false())
    }
}
