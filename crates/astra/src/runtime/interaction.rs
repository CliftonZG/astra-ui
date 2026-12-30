//! Grouped transient pointer drag and modifier interaction state on [`crate::AstraApp`].

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlDragKind {
    RangeLower,
    RangeUpper,
    Knob,
    DragValue,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ControlDrag {
    pub(crate) node_id: u64,
    pub(crate) kind: ControlDragKind,
    pub(crate) anchor_x: f32,
    pub(crate) anchor_y: f32,
    pub(crate) start_val: f64,
}

/// Active multi-touch contact tracked independently by contact `id`.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveTouch {
    pub id: u64,
    pub target_id: Option<u64>,
    pub action: Option<String>,
    pub preserve_focus: bool,
    pub start_x: f32,
    pub start_y: f32,
    pub last_x: f32,
    pub last_y: f32,
}

/// Grouped transient pointer/modifier interaction state on [`crate::AstraApp`].
#[derive(Debug, Clone, Default)]
pub(crate) struct InteractionState {
    pub(crate) dragging_slider: Option<u64>,
    pub(crate) dragging_control: Option<ControlDrag>,
    pub(crate) dragging_text_id: Option<u64>,
    pub(crate) dragging_split_id: Option<u64>,
    /// Pointer start `(x, y)` and pre-drag ratio captured when a divider drag begins.
    pub(crate) split_drag_origin: Option<(f32, f32, f32)>,
    /// Tab-drag capture (mirrors `dragging_split_id`); `None` when idle.
    pub(crate) dragging_tab: Option<crate::layout::dock_input::DragTab>,
    /// Active pointer drag on a named interactive `Canvas` (`node_id`, `name`, `rect`, `last_x`, `last_y`).
    pub(crate) dragging_canvas: Option<(u64, String, astra_render::Rect, f32, f32)>,
    /// Concurrent active touch contacts keyed by `pointer_id`.
    pub(crate) active_touches: std::collections::BTreeMap<u64, ActiveTouch>,
    pub(crate) shift_held: bool,
}

impl InteractionState {
    pub(crate) fn clear_drags(&mut self) {
        self.dragging_slider = None;
        self.dragging_control = None;
        self.dragging_text_id = None;
        self.dragging_split_id = None;
        self.split_drag_origin = None;
        self.dragging_tab = None;
        self.dragging_canvas = None;
        self.active_touches.clear();
    }

    pub(crate) fn clear_node(&mut self, id: u64) {
        if self.dragging_slider == Some(id) {
            self.dragging_slider = None;
        }
        if self.dragging_text_id == Some(id) {
            self.dragging_text_id = None;
        }
        if self.dragging_split_id == Some(id) {
            self.dragging_split_id = None;
            self.split_drag_origin = None;
        }
        if self
            .dragging_tab
            .as_ref()
            .is_some_and(|d| d.tab_node_id == id)
        {
            self.dragging_tab = None;
        }
        if self
            .dragging_control
            .as_ref()
            .is_some_and(|d| d.node_id == id)
        {
            self.dragging_control = None;
        }
        if self.dragging_canvas.as_ref().is_some_and(|c| c.0 == id) {
            self.dragging_canvas = None;
        }
        self.active_touches
            .retain(|_, touch| touch.target_id != Some(id));
    }

    #[must_use]
    pub(crate) fn is_dragging_split(&self) -> bool {
        self.dragging_split_id.is_some() || self.split_drag_origin.is_some()
    }

    #[must_use]
    pub(crate) fn has_active_drag(&self) -> bool {
        self.dragging_slider.is_some()
            || self.dragging_canvas.is_some()
            || self.dragging_text_id.is_some()
            || self.dragging_split_id.is_some()
            || self.dragging_tab.is_some()
            || self.dragging_control.is_some()
    }

    #[must_use]
    pub(crate) const fn precision_scale(&self) -> f64 {
        if self.shift_held {
            0.2
        } else {
            1.0
        }
    }
}
