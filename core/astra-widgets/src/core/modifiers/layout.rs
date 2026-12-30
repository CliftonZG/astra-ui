//! Layout, styling and resource methods on the public `ViewExt` trait.
// Keep a single extension trait so importing ViewExt enables every modifier.
macro_rules! layout_modifiers {
    () => {
        /// Applies uniform padding in logical pixels.
        fn pad(self, px: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| m.padding = Some(px))
        }

        /// Applies symmetric horizontal and vertical padding in logical pixels.
        fn pad_xy(self, horizontal: f32, vertical: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.padding_edges = Some([vertical, horizontal, vertical, horizontal]);
            })
        }

        /// Applies explicit `(top, right, bottom, left)` padding in logical pixels.
        fn pad_edges(self, top: f32, right: f32, bottom: f32, left: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.padding_edges = Some([top, right, bottom, left])
            })
        }

        /// Applies direction-aware `(start, top, end, bottom)` padding in logical pixels.
        /// In LTR, `start` maps to left and `end` maps to right; in RTL they swap.
        fn pad_logical(self, start: f32, top: f32, end: f32, bottom: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.padding_logical =
                    Some([start.max(0.0), top.max(0.0), end.max(0.0), bottom.max(0.0)]);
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
        fn pad_directional(
            self,
            start: f32,
            top: f32,
            end: f32,
            bottom: f32,
        ) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.padding_logical = Some([start, top, end, bottom]);
            })
        }

        /// Supplies a `{name}` placeholder value for a view using [`Self::resource_key`].
        fn resource_arg(
            self,
            name: impl Into<String>,
            value: impl Into<String>,
        ) -> ModifiedView<Self> {
            let entry = (name.into(), value.into());
            ModifiedView::new(self, move |m| {
                m.resource_args.get_or_insert_with(Vec::new).push(entry);
            })
        }

        /// Sets the corner radius in logical pixels.
        fn rounded(self, radius: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| m.corner_radius = Some(radius))
        }

        /// Expands this view to fill its parent's available width.
        fn fill_width(self) -> ModifiedView<Self> {
            ModifiedView::new(self, |m| m.width_fill = true)
        }

        /// Expands this view to fill its parent's available height.
        fn fill_height(self) -> ModifiedView<Self> {
            ModifiedView::new(self, |m| m.height_fill = true)
        }

        /// Expands this view to fill both width and height.
        fn fill_max_size(self) -> ModifiedView<Self> {
            ModifiedView::new(self, |m| {
                m.width_fill = true;
                m.height_fill = true;
            })
        }

        /// Sets an explicit fixed width in logical pixels.
        fn width(self, px: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| m.width = Some(px.max(0.0)))
        }

        /// Sets an explicit fixed height in logical pixels.
        fn height(self, px: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| m.height = Some(px.max(0.0)))
        }

        /// Sets explicit fixed `(width, height)` in logical pixels.
        fn size(self, width: f32, height: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.width = Some(width.max(0.0));
                m.height = Some(height.max(0.0));
            })
        }

        /// Sets minimum `(width, height)` bounds in logical pixels.
        fn min_size(self, min_w: f32, min_h: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.min_size = Some([min_w.max(0.0), min_h.max(0.0)])
            })
        }

        /// Sets maximum `(width, height)` bounds in logical pixels.
        fn max_size(self, max_w: f32, max_h: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| {
                m.max_size = Some([max_w.max(0.0), max_h.max(0.0)])
            })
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
            ModifiedView::new(self, move |m| m.border = Some((width.max(0.0), rgba)))
        }

        /// Clips this view's contents to its resolved bounding box.
        fn clip(self) -> ModifiedView<Self> {
            ModifiedView::new(self, |m| m.clip = true)
        }

        /// Allow children to paint and receive pointer input outside this container.
        fn overflow_visible(self) -> ModifiedView<Self> {
            ModifiedView::new(self, |modifiers| modifiers.clip = false)
        }

        /// Sets font size in logical points.
        fn text_size(self, pt: f32) -> ModifiedView<Self> {
            ModifiedView::new(self, move |m| m.font_size = Some(pt))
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
            ModifiedView::new(self, move |m| m.style_class = Some(class))
        }

        /// Give a text field or editor a unique name so edits follow it across layout changes.
        fn field_id(self, name: impl Into<String>) -> ModifiedView<Self> {
            let name = name.into();
            ModifiedView::new(self, move |modifiers| modifiers.field_id = Some(name))
        }
    };
}
pub(super) use layout_modifiers;
