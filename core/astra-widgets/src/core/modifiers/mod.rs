//! Universal chainable view modifiers usable on **every** Astra widget and custom component.

mod modified_view;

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

    /// Applies uniform padding in logical pixels.
    fn pad(self, px: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.padding = Some(px)),
        }
    }

    /// Applies symmetric horizontal and vertical padding in logical pixels.
    fn pad_xy(self, horizontal: f32, vertical: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| {
                m.padding_edges = Some([vertical, horizontal, vertical, horizontal]);
            }),
        }
    }

    /// Applies explicit `(top, right, bottom, left)` padding in logical pixels.
    fn pad_edges(self, top: f32, right: f32, bottom: f32, left: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.padding_edges = Some([top, right, bottom, left])),
        }
    }

    /// Applies direction-aware `(start, top, end, bottom)` padding in logical pixels.
    /// In LTR, `start` maps to left and `end` maps to right; in RTL they swap.
    fn pad_logical(self, start: f32, top: f32, end: f32, bottom: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            m.padding_logical = Some([start.max(0.0), top.max(0.0), end.max(0.0), bottom.max(0.0)]);
        })
    }

    /// Sets logical leading padding (`left` in LTR, `right` in RTL).
    fn pad_start(self, px: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            let mut edges = m.padding_logical.unwrap_or_else(|| {
                let base = m.padding.unwrap_or(0.0).max(0.0);
                [base, base, base, base]
            });
            edges[0] = px.max(0.0);
            m.padding_logical = Some(edges);
        })
    }

    /// Sets logical trailing padding (`right` in LTR, `left` in RTL).
    fn pad_end(self, px: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            let mut edges = m.padding_logical.unwrap_or_else(|| {
                let base = m.padding.unwrap_or(0.0).max(0.0);
                [base, base, base, base]
            });
            edges[2] = px.max(0.0);
            m.padding_logical = Some(edges);
        })
    }

    /// Overrides the layout direction for this subtree.
    fn layout_direction(self, dir: crate::FlowDirection) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| m.layout_direction = Some(dir))
    }

    /// Forces left-to-right layout for this subtree (for example, code editors in an RTL app).
    fn ltr(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| {
            m.layout_direction = Some(crate::FlowDirection::Ltr)
        })
    }

    /// Forces right-to-left layout for this subtree.
    fn rtl(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| {
            m.layout_direction = Some(crate::FlowDirection::Rtl)
        })
    }

    /// Binds this view's displayed label or placeholder to a stable localization key.
    fn resource_key(self, key: impl Into<String>) -> ModifiedView<Self> {
        let key = key.into();
        ModifiedView::new(self, move |m| m.resource_key = Some(key))
    }

    /// Supplies `{placeholder}` arguments substituted into this view's localized template.
    fn resource_args(
        self,
        args: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> ModifiedView<Self> {
        let pairs: Vec<(String, String)> = args
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect();
        ModifiedView::new(self, move |m| m.resource_args = Some(pairs))
    }

    /// Applies direction-aware `(start, top, end, bottom)` padding resolved in LTR or RTL.
    fn pad_directional(self, start: f32, top: f32, end: f32, bottom: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            m.padding_logical = Some([start, top, end, bottom]);
        })
    }

    /// Supplies a `{name}` placeholder value for a view using [`Self::resource_key`].
    fn resource_arg(self, name: impl Into<String>, value: impl Into<String>) -> ModifiedView<Self> {
        let entry = (name.into(), value.into());
        ModifiedView::new(self, move |m| {
            m.resource_args.get_or_insert_with(Vec::new).push(entry);
        })
    }

    /// Sets the corner radius in logical pixels.
    fn rounded(self, radius: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.corner_radius = Some(radius)),
        }
    }

    /// Expands this view to fill its parent's available width.
    fn fill_width(self) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(|m| m.width_fill = true),
        }
    }

    /// Expands this view to fill its parent's available height.
    fn fill_height(self) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(|m| m.height_fill = true),
        }
    }

    /// Expands this view to fill both width and height.
    fn fill_max_size(self) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(|m| {
                m.width_fill = true;
                m.height_fill = true;
            }),
        }
    }

    /// Sets an explicit fixed width in logical pixels.
    fn width(self, px: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.width = Some(px.max(0.0))),
        }
    }

    /// Sets an explicit fixed height in logical pixels.
    fn height(self, px: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.height = Some(px.max(0.0))),
        }
    }

    /// Sets explicit fixed `(width, height)` in logical pixels.
    fn size(self, width: f32, height: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| {
                m.width = Some(width.max(0.0));
                m.height = Some(height.max(0.0));
            }),
        }
    }

    /// Sets minimum `(width, height)` bounds in logical pixels.
    fn min_size(self, min_w: f32, min_h: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.min_size = Some([min_w.max(0.0), min_h.max(0.0)])),
        }
    }

    /// Sets maximum `(width, height)` bounds in logical pixels.
    fn max_size(self, max_w: f32, max_h: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.max_size = Some([max_w.max(0.0), max_h.max(0.0)])),
        }
    }

    /// Sets maximum width in logical pixels while preserving any existing maximum height.
    fn max_width(self, max_w: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            let max_h = m.max_size.map_or(f32::INFINITY, |s| s[1]);
            m.max_size = Some([max_w.max(0.0), max_h]);
        })
    }

    /// Sets maximum height in logical pixels while preserving any existing maximum width.
    fn max_height(self, max_h: f32) -> ModifiedView<Self> {
        ModifiedView::new(self, move |m| {
            let max_w = m.max_size.map_or(f32::INFINITY, |s| s[0]);
            m.max_size = Some([max_w, max_h.max(0.0)]);
        })
    }

    /// Draws a rounded border stroke with logical `width` and RGBA color.
    fn border(self, width: f32, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.border = Some((width.max(0.0), rgba))),
        }
    }

    /// Clips this view's contents to its resolved bounding box.
    fn clip(self) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(|m| m.clip = true),
        }
    }

    /// Sets font size in logical points.
    fn text_size(self, pt: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.font_size = Some(pt)),
        }
    }

    /// Draws a soft drop shadow behind this view's rounded background.
    ///
    /// `blur` is in logical pixels and `rgba` is `[r, g, b, a]` in `0.0..=1.0`.
    /// Views that paint no box background ignore the shadow; `blur <= 0.0` or a
    /// transparent color disables it.
    fn shadow(self, blur: f32, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let shadow = DropShadow {
            blur: blur.max(0.0),
            color: rgba.into(),
        };
        ModifiedView::new(self, move |m| m.shadow = Some(shadow))
    }

    /// Sets regular (400) font weight.
    fn regular(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| {
            m.font_weight = Some(crate::FontWeightMode::Regular)
        })
    }

    /// Sets medium (500) font weight.
    fn medium(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| {
            m.font_weight = Some(crate::FontWeightMode::Medium)
        })
    }

    /// Sets semibold (600) font weight.
    fn semibold(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| {
            m.font_weight = Some(crate::FontWeightMode::SemiBold)
        })
    }

    /// Sets bold (700) font weight.
    fn bold(self) -> ModifiedView<Self> {
        ModifiedView::new(self, |m| m.font_weight = Some(crate::FontWeightMode::Bold))
    }

    /// Attaches a stylesheet class name.
    fn style_class(self, class: impl Into<String>) -> ModifiedView<Self> {
        let class = class.into();
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.style_class = Some(class)),
        }
    }

    /// Give a text field or editor a unique name so edits follow it across layout changes.
    fn field_id(self, name: impl Into<String>) -> ModifiedView<Self> {
        let name = name.into();
        ModifiedView::new(self, move |modifiers| modifiers.field_id = Some(name))
    }

    /// Attaches an action identifier dispatched by host runners on click/activate.
    fn on_click_id(self, action_id: impl Into<String>) -> ModifiedView<Self> {
        let action_id = action_id.into();
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.on_click = Some(action_id)),
        }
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
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.flex_grow = Some(grow.max(0.0))),
        }
    }

    /// Sets an explicit foreground RGBA color (`[r, g, b, a]` in `0.0..=1.0` or `Color`).
    fn foreground(self, rgba: impl Into<[f32; 4]>) -> ModifiedView<Self> {
        let rgba = rgba.into();
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.foreground = Some(rgba)),
        }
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
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.background = Some(rgba)),
        }
    }

    /// Opt-in frosted glass backdrop blur (logical px) rendered via `DrawCommand::BackdropSurface`.
    fn frosted_glass(self, blur_radius: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.glass_blur = Some(blur_radius.max(0.0))),
        }
    }

    /// Sets optional letter-spacing / tracking in logical pixels (negative tightens display headings).
    fn letter_spacing(self, px: f32) -> ModifiedView<Self> {
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.letter_spacing = Some(px)),
        }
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
        ModifiedView {
            inner: self,
            apply: Box::new(move |m| m.align_items = Some(align)),
        }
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

impl<V: View + Sized> ViewExt for V {}

#[cfg(test)]
mod tests;
