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

use astra_widgets::{Button, Checkbox, HStack, ProgressBar, Slider, Switch, Text, VStack, ZStack};

/// Creates a text label view.
#[must_use]
pub fn text(content: impl Into<String>) -> Text {
    Text::new(content)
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
