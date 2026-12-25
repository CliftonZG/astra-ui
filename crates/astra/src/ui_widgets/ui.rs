//! Beginner-friendly UI builder functions and declarative layout macros.
//!
//! These helpers expand directly to standard `astra-widgets` types so you get
//! full `rust-analyzer` autocomplete, clear type errors, and zero proc-macro magic.
//!
//! # Example
//!
//! ```rust
//! use astra::prelude::*;
//!
//! let view = col![12.0;
//!     text("Preferences").font_size(22.0),
//!     row![8.0;
//!         switch("Liquid Glass", true),
//!         button("Apply").style(ButtonStyle::Primary),
//!     ],
//! ];
//! ```

use astra_widgets::{
    Button, Checkbox, HStack, ProgressBar, Slider, Switch, Text, VStack, View, ViewId,
    ViewModifier, ViewNode, ZStack,
};

/// Flexible empty spacer leaf that expands to consume free main-axis space inside a stack.
pub struct Spacer;

impl View for Spacer {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Spacer".into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier {
                flex_grow: Some(1.0),
                ..ViewModifier::default()
            },
            children: Vec::new(),
        }
    }
}

/// Vector SDF icon widget rendered via `astra-text`'s built-in icon atlas.
pub struct Icon {
    pub name: String,
    pub size: f32,
}

impl View for Icon {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "Icon".into(),
            label: Some(self.name.into()),
            spacing: self.size.max(4.0),
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

/// Solid circular dot / badge primitive.
pub struct Dot {
    pub diameter: f32,
}

impl View for Dot {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let d = self.diameter.max(2.0);
        ViewNode {
            id,
            kind: "Dot".into(),
            label: None,
            spacing: d,
            modifiers: ViewModifier {
                corner_radius: Some(d * 0.5),
                ..ViewModifier::default()
            },
            children: Vec::new(),
        }
    }
}

/// Creates a flexible empty [`Spacer`] that expands inside `row!` / `col!`.
#[must_use]
pub fn spacer() -> Spacer {
    Spacer
}

/// Creates an SDF [`Icon`] with logical pixel size `size`.
#[must_use]
pub fn icon(name: impl Into<String>, size: f32) -> Icon {
    Icon {
        name: name.into(),
        size,
    }
}

/// Creates a circular status [`Dot`] with logical diameter `diameter`.
#[must_use]
pub fn dot(diameter: f32) -> Dot {
    Dot { diameter }
}

/// 1 physical-pixel hairline divider (`horizontal` by default).
pub struct Divider {
    pub vertical: bool,
}

impl View for Divider {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: if self.vertical { "VDivider" } else { "Divider" }.into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier {
                width_fill: !self.vertical,
                ..ViewModifier::default()
            },
            children: Vec::new(),
        }
    }
}

/// Creates a horizontal 1-physical-pixel [`Divider`].
#[must_use]
pub fn divider() -> Divider {
    Divider { vertical: false }
}

/// Creates a vertical 1-physical-pixel [`Divider`].
#[must_use]
pub fn vertical_divider() -> Divider {
    Divider { vertical: true }
}

/// Decorated single-child box / surface container supporting padding, background, border,
/// rounding, explicit sizing, and min/max bounds.
pub struct Container {
    child: Option<ViewNode>,
}

impl Container {
    /// Creates an empty [`Container`].
    #[must_use]
    pub fn empty() -> Self {
        Self { child: None }
    }

    /// Creates a [`Container`] wrapping `child`.
    #[must_use]
    pub fn new(child: impl View) -> Self {
        let mut next = 10_000;
        Self {
            child: Some(child.into_node(&mut next)),
        }
    }
}

impl View for Container {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let children = match self.child {
            Some(mut c) => {
                renumber_view_node(&mut c, next_id);
                vec![c]
            }
            None => Vec::new(),
        };
        ViewNode {
            id,
            kind: "Container".into(),
            label: None,
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children,
        }
    }
}

fn renumber_view_node(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber_view_node(child, next_id);
    }
}

/// Creates a decorated [`Container`] wrapping `child` (Compose `Box` / Flutter `Container` equivalent).
#[must_use]
pub fn container(child: impl View) -> Container {
    Container::new(child)
}

/// Creates an empty [`Container`] box (useful for colored swatches, separators, and placeholders).
#[must_use]
pub fn box_view() -> Container {
    Container::empty()
}

/// Creates a text label view.
#[must_use]
pub fn text(content: impl Into<String>) -> Text {
    Text::new(content)
}

/// Creates a single-line input. Use `field_id` to keep edits across layout changes.
///
/// ```
/// use astra::prelude::*;
/// let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
/// let field = text_field("Search files").field_id("query");
/// app.mount_and_render(field, Constraints { max_width: 320.0, max_height: 32.0 });
/// app.focus_field("query");
/// app.set_field_value("query", "main.rs");
/// assert_eq!(app.field_value("query"), Some("main.rs"));
/// ```
#[must_use]
pub fn text_field(placeholder: impl Into<String>) -> astra_widgets::TextField {
    astra_widgets::TextField {
        placeholder: placeholder.into(),
    }
}

/// Creates a single-line [`astra_widgets::TextField`] bound two-way to a reactive `Signal<String>`.
///
/// Tracks the previous `(signal_value, field_value)` pair per `field_id` so:
/// - Typing in the field updates `value` cleanly.
/// - External `value.set(...)` calls (e.g., Preset / Reset buttons) update the field buffer.
/// - Idle redraws perform zero redundant writes.
#[must_use]
pub fn text_field_bound(
    placeholder: impl Into<String>,
    field_id: &str,
    value: astra_reactive::CxSignal<String>,
) -> astra_widgets::ModifiedView<astra_widgets::TextField> {
    use astra_widgets::ViewExt;
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static SHADOW: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    }
    let sig_val = value.get();
    let field_val = astra_widgets::current_field_value(field_id);
    SHADOW.with(|cell| {
        let mut map = cell.borrow_mut();
        match (map.get(field_id).cloned(), field_val) {
            (None, _) => {
                astra_widgets::request_set_field_value(field_id, sig_val.clone());
                map.insert(field_id.to_owned(), sig_val);
            }
            (Some(prev), Some(live)) if live != prev => {
                value.set(live.clone());
                map.insert(field_id.to_owned(), live);
            }
            (Some(prev), _) if sig_val != prev => {
                astra_widgets::request_set_field_value(field_id, sig_val.clone());
                map.insert(field_id.to_owned(), sig_val);
            }
            _ => {}
        }
    });
    text_field(placeholder).field_id(field_id)
}

/// Creates a clickable button view.
#[must_use]
pub fn button(label: impl Into<String>) -> Button {
    Button::new(label)
}

/// Creates an empty vertical stack container. Prefer [`crate::col!`] when listing children inline.
#[must_use]
pub fn vstack(spacing: f32) -> VStack {
    VStack::new(spacing)
}

/// Creates an empty horizontal stack container. Prefer [`crate::row!`] when listing children inline.
#[must_use]
pub fn hstack(spacing: f32) -> HStack {
    HStack::new(spacing)
}

/// Creates a z-axis overlay stack container.
#[must_use]
pub fn zstack() -> ZStack {
    ZStack::new()
}

/// Creates a labeled on/off toggle switch.
#[must_use]
pub fn switch(label: impl Into<String>, on: bool) -> Switch {
    Switch::new(on).label(label)
}

/// Creates a labeled checkbox.
#[must_use]
pub fn checkbox(label: impl Into<String>, checked: bool) -> Checkbox {
    Checkbox::new(label, checked)
}

/// Creates a range slider clamped to `[min, max]`.
#[must_use]
pub fn slider(value: f32, min: f32, max: f32) -> Slider {
    Slider::new(value, min, max)
}

/// Creates a determinate horizontal progress bar in `[0.0, 1.0]`.
#[must_use]
pub fn progress_bar(progress: f32) -> ProgressBar {
    ProgressBar::new(progress)
}

/// Builds a vertical [`VStack`] with readable, nested child syntax.
///
/// ```rust
/// use astra::prelude::*;
///
/// let header = col![8.0;
///     text("Title").font_size(24.0),
///     text("Subtitle"),
/// ];
/// # let _ = header;
/// ```
#[macro_export]
macro_rules! col {
    ($spacing:expr; $($child:expr),* $(,)?) => {{
        let mut stack = $crate::widgets::VStack::new($spacing);
        $(
            stack = stack.push($child);
        )*
        stack
    }};
    ($($child:expr),* $(,)?) => {
        $crate::col![0.0; $($child),*]
    };
}

/// Builds a horizontal [`HStack`] with readable, nested child syntax.
///
/// ```rust
/// use astra::prelude::*;
///
/// let actions = row![12.0;
///     button("Cancel"),
///     button("Save").style(ButtonStyle::Primary),
/// ];
/// # let _ = actions;
/// ```
#[macro_export]
macro_rules! row {
    ($spacing:expr; $($child:expr),* $(,)?) => {{
        let mut stack = $crate::widgets::HStack::new($spacing);
        $(
            stack = stack.push($child);
        )*
        stack
    }};
    ($($child:expr),* $(,)?) => {
        $crate::row![0.0; $($child),*]
    };
}
