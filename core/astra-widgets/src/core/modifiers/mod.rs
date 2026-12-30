//! Universal chainable view modifiers usable on **every** Astra widget and custom component.

mod either;
mod layout;
mod modified_view;

pub use either::{either_view, EitherView};

pub use modified_view::ModifiedView;

use crate::semantics::SemanticsRoleTag;
use crate::view::{DropShadow, View};

/// Uniform chainable modifier methods available on every type implementing [`View`].
///
/// Method names (`pad`, `rounded`, `fill_width`, `text_size`, `bold`, `on_click_id`)
/// are intentionally concise and never shadow inherent widget constructors or setters.
pub trait ViewExt: View + Sized {
    /// Preserve a compatible view's identity across sibling insertions and reorders
    /// when the host reconciles its view.
    /// Keys must be unique among siblings; they are not translation or action IDs.
    fn key(self, key: impl Into<String>) -> ModifiedView<Self> {
        let key = key.into();
        ModifiedView::new(self, move |modifiers| modifiers.key = Some(key))
    }

    layout::layout_modifiers!();

    /// Attaches an action identifier dispatched by host runners on click/activate.
    fn on_click_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_click = Some(action_id))
    }

    /// Attaches a typed closure callback triggered on click/activate (no magic action-ID strings).
    #[track_caller]
    fn on_click(self, handler: impl FnMut() + 'static) -> ModifiedView<Self> {
        let id = crate::callbacks::register_click_handler(handler);
        self.on_click_id(id)
    }

    /// Attaches a typed normalized (`0.0..=1.0`) value callback for dragging sliders.
    #[track_caller]
    fn on_slider_change(self, handler: impl FnMut(f32) + 'static) -> ModifiedView<Self> {
        let id = crate::callbacks::register_slider_handler(handler);
        self.on_click_id(id)
    }

    /// Attaches a submit callback for a single-line text field, invoked with the field's current
    /// text when the user presses Enter in it. The handler id rides the same action slot as
    /// `on_click`; the event loop recognises it via `is_text_action` and dispatches the text
    /// instead of a plain click. Use on a `text_field(..).field_id(..)` to react to submitted
    /// input without per-keystroke events.
    #[track_caller]
    fn on_text_submit(self, handler: impl FnMut(String) + 'static) -> ModifiedView<Self> {
        let id = crate::callbacks::register_text_handler(handler);
        self.on_click_id(id)
    }

    /// Declares the accessible role so screen readers announce this view as a real control
    /// instead of defaulting a custom container to a group. Interactive roles
    /// (`Button`, `Checkbox`, `Switch`, `Slider`, `Link`, `ListItem`) also make the node
    /// keyboard- and assistive-technology-focusable.
    fn role(self, role: SemanticsRoleTag) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.role = Some(role))
    }

    /// Overrides the accessible name announced by assistive technology, independent of the
    /// visual label and localization key.
    fn a11y_label(self, label: impl Into<String>) -> ModifiedView<Self> {
        let label = label.into();
        ModifiedView::new(self, move |m| m.a11y_label = Some(label))
    }

    /// Marks this control selected (a tab, nav row, or list item), surfaced as
    /// `SemanticsState.selected` (ARIA `aria-selected`). For checkbox/switch/toggle value state
    /// use the widget's own checked state, which surfaces as `SemanticsState.checked`.
    fn selected(self, selected: bool) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.selected = Some(selected))
    }

    /// Disables this control: inert to pointer, keyboard, and assistive-technology activation,
    /// skipped by `Tab` traversal, and announced with `SemanticsState.disabled = true`.
    /// Equivalent to [`Self::enabled`]`(false)`.
    fn disabled(self, disabled: bool) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.enabled = Some(!disabled))
    }

    /// Enables or disables this control. `enabled(false)` is equivalent to
    /// [`Self::disabled`]`(true)`.
    fn enabled(self, enabled: bool) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.enabled = Some(enabled))
    }

    /// Prevents pointer activation from stealing keyboard focus or moving an active `TextField`
    /// caret. Useful for on-screen keyboard keys, formatting toolbars, and floating palettes.
    fn preserve_focus(self, preserve: bool) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.preserve_focus = Some(preserve))
    }

    /// Sets the `flex_grow` factor for distributing free main-axis space inside a parent stack.
    fn flex_grow(self, grow: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.flex_grow = Some(grow.max(0.0)))
    }

    /// Sets an explicit foreground RGBA color (`[r, g, b, a]` in `0.0..=1.0` or `Color`).
    fn foreground(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView::new(self, move |m| m.foreground = Some(rgba))
    }

    /// Alias for [`Self::foreground`] — sets the foreground text/icon color.
    fn color(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        self.foreground(rgba)
    }

    /// Softens secondary/subtitle text contrast by lowering opacity to `0.65`.
    fn muted(self) -> ModifiedView<Self> {
        self.opacity(0.65)
    }

    /// Sets an explicit background RGBA color (`[r, g, b, a]` in `0.0..=1.0` or `Color`).
    fn background(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView::new(self, move |m| m.background = Some(rgba))
    }

    /// Opt-in frosted glass backdrop blur (logical px) rendered via `DrawCommand::BackdropSurface`.
    fn frosted_glass(self, blur_radius: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.glass_blur = Some(blur_radius.max(0.0)))
    }

    /// Sets optional letter-spacing / tracking in logical pixels (negative tightens display headings).
    fn letter_spacing(self, px: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.letter_spacing = Some(px))
    }

    /// Paints `rgba` behind a container while the pointer is over it (rows, custom buttons).
    fn hover_background(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView::new(self, move |m| m.hover_background = Some(rgba))
    }

    /// Disables the default theme hover reaction on this view (e.g. inert buttons).
    fn no_hover(self) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.hover_enabled = Some(false))
    }

    /// Overrides the label/foreground color while hovered.
    fn hover_foreground(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView::new(self, move |m| {
            m.hover_style.get_or_insert_with(Default::default).foreground = Some(rgba);
        })
    }

    /// Overrides the border color while hovered.
    fn hover_border(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView::new(self, move |m| {
            m.hover_style.get_or_insert_with(Default::default).border = Some(rgba);
        })
    }

    /// Multiplies painted alpha by `alpha` (`0.0..=1.0`) while hovered.
    fn hover_opacity(self, alpha: f32) -> ModifiedView<Self> {
        let alpha = alpha.clamp(0.0, 1.0);
        ModifiedView::new(self, move |m| {
            m.hover_style.get_or_insert_with(Default::default).opacity = Some(alpha);
        })
    }

    /// Scales the painted node box around its center while hovered (e.g. `1.06` to expand 6%).
    fn hover_scale(self, factor: f32) -> ModifiedView<Self> {
        let factor = if factor.is_finite() {
            factor.clamp(0.5, 2.0)
        } else {
            1.0
        };
        ModifiedView::new(self, move |m| {
            m.hover_style.get_or_insert_with(Default::default).scale = Some(factor);
        })
    }

    /// Configures an optional hover transition duration in seconds (`0.0` = instant snap).
    fn hover_transition(self, duration_secs: f32) -> ModifiedView<Self> {
        let secs = duration_secs.max(0.0);
        ModifiedView::new(self, move |m| {
            m.hover_style.get_or_insert_with(Default::default).transition_secs = Some(secs);
        })
    }

    /// Replaces the view's optional [`crate::HoverStyle`] overrides.
    fn hover_style(self, style: crate::HoverStyle) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.hover_style = Some(style))
    }

    /// Sets cross-axis alignment for flex and stack containers.
    fn align_items(self, align: crate::CrossAlign) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.align_items = Some(align))
    }

    /// Sets main-axis distribution for flex and stack containers.
    fn justify_content(self, justify: crate::MainJustify) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.justify_content = Some(justify))
    }

    /// Sets view opacity clamped to `0.0..=1.0`.
    fn opacity(self, alpha: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.opacity = Some(alpha.clamp(0.0, 1.0)))
    }

    /// Applies uniform outer margin in logical pixels.
    fn margin(self, px: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.margin = Some([px, px, px, px]))
    }

    /// Applies symmetric horizontal and vertical outer margin in logical pixels.
    fn margin_xy(self, horizontal: f32, vertical: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            m.margin = Some([vertical, horizontal, vertical, horizontal]);
        })
    }

    /// Sets the preferred width-to-height aspect ratio.
    fn aspect_ratio(self, ratio: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.aspect_ratio = Some(ratio.max(0.0)))
    }

    /// Sets the `flex_shrink` factor when a parent stack overflows along its main axis.
    fn flex_shrink(self, shrink: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.flex_shrink = Some(shrink.max(0.0)))
    }

    /// Sets the initial main-axis `flex_basis` size in logical pixels.
    fn flex_basis(self, basis: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.flex_basis = Some(basis.max(0.0)))
    }

    /// Enables line wrapping for flex container children.
    fn flex_wrap(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| m.flex_wrap = true)
    }

    /// Selects the default monospace font family (`"monospace"`).
    fn mono(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| m.font_family = Some("monospace".into()))
    }

    /// Sets an explicit font family name.
    fn font_family(self, family: impl Into<String>) -> ModifiedView<Self> {
        let family = family.into();
        ModifiedView::new(self, move |m| m.font_family = Some(family))
    }

    /// Sets explicit line height in logical pixels or multiplier.
    fn line_height(self, height: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.line_height = Some(height.max(0.0)))
    }

    /// Sets horizontal text alignment.
    fn text_align(self, align: crate::TextAlignMode) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.text_align = Some(align))
    }

    /// Limits rendered text to at most `lines` lines.
    fn max_lines(self, lines: usize) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.max_lines = Some(lines))
    }

    /// Controls whether text wraps across lines.
    fn wrap(self, wrap: bool) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.wrap = Some(wrap))
    }

    /// Truncates overflowing text with an ellipsis.
    fn ellipsis(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| m.ellipsis = true)
    }

    /// Attaches an action identifier dispatched on pointer hover.
    fn on_hover_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_hover = Some(action_id))
    }

    /// Attaches an action identifier dispatched on secondary/right click.
    fn on_right_click_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_right_click = Some(action_id))
    }

    /// Runs `handler` on a secondary (right) click. Shares the click-handler registry with
    /// [`Self::on_click`], so it is invoked the same way.
    fn on_right_click(self, handler: impl FnMut() + 'static) -> ModifiedView<Self> {
        let id = crate::callbacks::register_click_handler(handler);
        self.on_right_click_id(id)
    }

    /// Attaches an action identifier dispatched on middle click (e.g. closing tabs).
    fn on_middle_click_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_middle_click = Some(action_id))
    }

    /// Attaches an action identifier dispatched on double click.
    fn on_double_click_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_double_click = Some(action_id))
    }

    /// Attaches an action identifier dispatched during drag gestures.
    fn on_drag_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView::new(self, move |m| m.on_drag = Some(action_id))
    }

    /// Sets the pointer cursor style (e.g. `"pointer"`, `"text"`, `"grab"`).
    fn cursor(self, cursor: impl Into<String>) -> ModifiedView<Self> {
        let cursor = cursor.into();
        ModifiedView::new(self, move |m| m.cursor = Some(cursor))
    }

    /// Type-erases any [`View`] into a [`crate::view::ViewNode`] so divergent `if`/`else`
    /// branches can return a single concrete view type without extra wrapper helpers.
    fn erase(self) -> crate::view::ViewNode {
        let mut next = 0;
        self.into_node(&mut next)
    }

    /// Conditionally applies a modifier closure without causing `ModifiedView` type mismatches.
    ///
    /// Returns a type-erased [`crate::view::ViewNode`] so both branches unify cleanly:
    /// `text(label).font_size(11.0).when(is_active, |v| v.bold().ellipsis())`.
    fn when<R: View>(self, condition: bool, f: impl FnOnce(Self) -> R) -> crate::view::ViewNode {
        if condition {
            f(self).erase()
        } else {
            self.erase()
        }
    }

    /// Conditionally applies a modifier closure when `value` is `Some`, unifying both branches
    /// into a [`crate::view::ViewNode`].
    fn if_some<T, R: View>(
        self,
        value: Option<T>,
        f: impl FnOnce(Self, T) -> R,
    ) -> crate::view::ViewNode {
        match value {
            Some(v) => f(self, v).erase(),
            None => self.erase(),
        }
    }
}

impl<V: View + Sized> ViewExt for V {}

#[cfg(test)]
mod tests;
