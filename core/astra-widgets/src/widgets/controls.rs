//! Core declarative layout containers and basic interactive controls.

use crate::view::{ButtonStyle, View, ViewId, ViewModifier, ViewNode};

type ViewBuilder = Box<dyn FnOnce(&mut u64) -> ViewNode>;

fn alloc_id(next_id: &mut u64) -> ViewId {
    let id = ViewId(*next_id);
    *next_id += 1;
    id
}

/// Vertical stack container.
pub struct VStack {
    pub spacing: f32,
    pub children: Vec<ViewBuilder>,
    pub modifiers: ViewModifier,
}

impl VStack {
    #[must_use]
    pub fn new(spacing: f32) -> Self {
        Self {
            spacing,
            children: Vec::new(),
            modifiers: ViewModifier::container(),
        }
    }

    #[must_use]
    pub fn push<V: View + 'static>(mut self, child: V) -> Self {
        self.children.push(Box::new(move |id| child.into_node(id)));
        self
    }

    /// Conditionally appends `child` when `Some` without breaking fluent chaining.
    #[must_use]
    pub fn push_opt<V: View + 'static>(self, child: Option<V>) -> Self {
        match child {
            Some(c) => self.push(c),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `value` is `Some`.
    #[must_use]
    pub fn push_some<T, V: View + 'static>(
        self,
        value: Option<T>,
        build: impl FnOnce(T) -> V,
    ) -> Self {
        match value {
            Some(v) => self.push(build(v)),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `cond` is `true`.
    #[must_use]
    pub fn push_if<V: View + 'static>(self, cond: bool, build: impl FnOnce() -> V) -> Self {
        if cond {
            self.push(build())
        } else {
            self
        }
    }

    /// Appends every view yielded by `children` in order.
    #[must_use]
    pub fn extend_views<V: View + 'static>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        for child in children {
            self.children.push(Box::new(move |id| child.into_node(id)));
        }
        self
    }

    /// Sets cross-axis alignment directly on `VStack` without wrapping in `ModifiedView`.
    #[must_use]
    pub fn align_items(mut self, align: crate::CrossAlign) -> Self {
        self.modifiers.align_items = Some(align);
        self
    }

    /// Sets main-axis justification directly on `VStack` without wrapping in `ModifiedView`.
    #[must_use]
    pub fn justify_content(mut self, justify: crate::MainJustify) -> Self {
        self.modifiers.justify_content = Some(justify);
        self
    }

    #[must_use]
    pub fn padding(mut self, px: f32) -> Self {
        self.modifiers.padding = Some(px);
        self
    }

    #[must_use]
    pub fn width_fill(mut self) -> Self {
        self.modifiers.width_fill = true;
        self
    }

    #[must_use]
    pub fn alignment(mut self, align: impl Into<String>) -> Self {
        self.modifiers.alignment = Some(align.into());
        self
    }
}

impl View for VStack {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = alloc_id(next_id);
        let children = self.children.into_iter().map(|f| f(next_id)).collect();
        ViewNode {
            id,
            kind: "VStack".into(),
            label: None,
            spacing: self.spacing,
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Horizontal stack container.
pub struct HStack {
    pub spacing: f32,
    pub children: Vec<ViewBuilder>,
    pub modifiers: ViewModifier,
}

impl HStack {
    #[must_use]
    pub fn new(spacing: f32) -> Self {
        Self {
            spacing,
            children: Vec::new(),
            modifiers: ViewModifier::container(),
        }
    }

    #[must_use]
    pub fn push<V: View + 'static>(mut self, child: V) -> Self {
        self.children.push(Box::new(move |id| child.into_node(id)));
        self
    }

    /// Conditionally appends `child` when `Some` without breaking fluent chaining.
    #[must_use]
    pub fn push_opt<V: View + 'static>(self, child: Option<V>) -> Self {
        match child {
            Some(c) => self.push(c),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `value` is `Some`.
    #[must_use]
    pub fn push_some<T, V: View + 'static>(
        self,
        value: Option<T>,
        build: impl FnOnce(T) -> V,
    ) -> Self {
        match value {
            Some(v) => self.push(build(v)),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `cond` is `true`.
    #[must_use]
    pub fn push_if<V: View + 'static>(self, cond: bool, build: impl FnOnce() -> V) -> Self {
        if cond {
            self.push(build())
        } else {
            self
        }
    }

    /// Appends every view yielded by `children` in order.
    #[must_use]
    pub fn extend_views<V: View + 'static>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        for child in children {
            self.children.push(Box::new(move |id| child.into_node(id)));
        }
        self
    }

    /// Sets cross-axis alignment directly on `HStack` without wrapping in `ModifiedView`.
    #[must_use]
    pub fn align_items(mut self, align: crate::CrossAlign) -> Self {
        self.modifiers.align_items = Some(align);
        self
    }

    /// Sets main-axis justification directly on `HStack` without wrapping in `ModifiedView`.
    #[must_use]
    pub fn justify_content(mut self, justify: crate::MainJustify) -> Self {
        self.modifiers.justify_content = Some(justify);
        self
    }
}

impl View for HStack {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = alloc_id(next_id);
        let children = self.children.into_iter().map(|f| f(next_id)).collect();
        ViewNode {
            id,
            kind: "HStack".into(),
            label: None,
            spacing: self.spacing,
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Overlapping layer stack container.
pub struct ZStack {
    pub children: Vec<ViewBuilder>,
    pub modifiers: ViewModifier,
}

impl ZStack {
    #[must_use]
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
            modifiers: ViewModifier::container(),
        }
    }

    #[must_use]
    pub fn push<V: View + 'static>(mut self, child: V) -> Self {
        self.children.push(Box::new(move |id| child.into_node(id)));
        self
    }

    /// Conditionally appends `child` when `Some` without breaking fluent chaining.
    #[must_use]
    pub fn push_opt<V: View + 'static>(self, child: Option<V>) -> Self {
        match child {
            Some(c) => self.push(c),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `value` is `Some`.
    #[must_use]
    pub fn push_some<T, V: View + 'static>(
        self,
        value: Option<T>,
        build: impl FnOnce(T) -> V,
    ) -> Self {
        match value {
            Some(v) => self.push(build(v)),
            None => self,
        }
    }

    /// Lazily builds and appends a child only when `cond` is `true`.
    #[must_use]
    pub fn push_if<V: View + 'static>(self, cond: bool, build: impl FnOnce() -> V) -> Self {
        if cond {
            self.push(build())
        } else {
            self
        }
    }

    /// Appends every view yielded by `children` in order.
    #[must_use]
    pub fn extend_views<V: View + 'static>(mut self, children: impl IntoIterator<Item = V>) -> Self {
        for child in children {
            self.children.push(Box::new(move |id| child.into_node(id)));
        }
        self
    }
}

impl Default for ZStack {
    fn default() -> Self {
        Self::new()
    }
}

impl View for ZStack {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = alloc_id(next_id);
        let children = self.children.into_iter().map(|f| f(next_id)).collect();
        ViewNode {
            id,
            kind: "ZStack".into(),
            label: None,
            spacing: 0.0,
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Text label widget.
pub struct Text {
    pub content: String,
    pub modifiers: ViewModifier,
}

impl Text {
    #[must_use]
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            modifiers: ViewModifier::default(),
        }
    }

    #[must_use]
    pub fn font_size(mut self, pt: f32) -> Self {
        self.modifiers.font_size = Some(pt);
        self
    }

    #[must_use]
    pub fn font_weight(mut self, weight: crate::FontWeightMode) -> Self {
        self.modifiers.font_weight = Some(weight);
        self
    }

    /// Sets regular (400) font weight.
    #[must_use]
    pub fn regular(mut self) -> Self {
        self.modifiers.font_weight = Some(crate::FontWeightMode::Regular);
        self
    }

    /// Sets medium (500) font weight.
    #[must_use]
    pub fn medium(mut self) -> Self {
        self.modifiers.font_weight = Some(crate::FontWeightMode::Medium);
        self
    }

    /// Sets semibold (600) font weight.
    #[must_use]
    pub fn semibold(mut self) -> Self {
        self.modifiers.font_weight = Some(crate::FontWeightMode::SemiBold);
        self
    }

    /// Sets bold (700) font weight.
    #[must_use]
    pub fn bold(mut self) -> Self {
        self.modifiers.font_weight = Some(crate::FontWeightMode::Bold);
        self
    }
}

impl View for Text {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "Text".into(),
            label: Some(self.content.into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// Push button widget.
pub struct Button {
    pub label: String,
    pub modifiers: ViewModifier,
}

impl Button {
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            modifiers: ViewModifier::default(),
        }
    }

    #[must_use]
    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.modifiers.button_style = Some(style);
        self
    }
}

impl View for Button {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "Button".into(),
            label: Some(self.label.into()),
            spacing: 0.0,
            modifiers: self.modifiers,
            children: Vec::new(),
        }
    }
}

/// Lightweight descriptors for remaining core controls.
pub struct TextField {
    pub placeholder: String,
}
impl View for TextField {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "TextField".into(),
            label: Some(self.placeholder.into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

pub struct Checkbox {
    pub label: String,
    pub checked: bool,
}
impl View for Checkbox {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "Checkbox".into(),
            label: Some(format!("{}:{}", self.label, self.checked).into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

pub struct Switch {
    pub on: bool,
}
impl View for Switch {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "Switch".into(),
            label: Some(self.on.to_string().into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

pub struct Slider {
    pub value: f32,
    pub min: f32,
    pub max: f32,
}
impl View for Slider {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "Slider".into(),
            label: Some(format!("{:.2}", self.value.clamp(self.min, self.max)).into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

pub struct ProgressBar {
    pub progress: f32,
}
impl View for ProgressBar {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        ViewNode {
            id: alloc_id(next_id),
            kind: "ProgressBar".into(),
            label: Some(format!("{:.2}", self.progress.clamp(0.0, 1.0)).into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}
