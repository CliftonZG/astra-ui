//! Serializable docking model ([`model`]) plus the interactive [`DockView`] builder ([`view`])
//! and its byte-stable geometry spec ([`spec`]).

pub mod model;
pub mod spec;
pub mod view;

pub use model::{DockLayout, DockPanel};
pub use spec::{BoundaryAxis, DockBoundary, DockPaneRect, DockSpec};
pub use view::{dock, dock_titled, DockView};
