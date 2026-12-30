//! Rich declarative widgets: [`ImageView`], [`Grid`], and multi-line [`TextEditor`].

use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect, TextAlign, TextWeightStyle};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{EditableTextState, View, ViewId, ViewModifier, ViewNode};

fn to_rgba(c: Color) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}
fn with_alpha(c: ColorRgba, a: f32) -> ColorRgba {
    ColorRgba {
        r: c.r,
        g: c.g,
        b: c.b,
        a,
    }
}

fn renumber_view_node(node: &mut ViewNode, next_id: &mut u64) {
    node.id = ViewId(*next_id);
    *next_id += 1;
    for child in &mut node.children {
        renumber_view_node(child, next_id);
    }
}

/// Content-scaling mode used when fitting an image texture inside a layout box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
    Fill,
}

impl ImageFit {
    /// Returns the canonical serialized name of this fit mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Contain => "contain",
            Self::Cover => "cover",
            Self::Fill => "fill",
        }
    }

    /// Computes the fitted destination rectangle inside `dst` for an image of size `(src_w, src_h)`.
    #[must_use]
    pub fn fit_rect(self, src_w: f32, src_h: f32, dst: Rect) -> Rect {
        if matches!(self, Self::Fill) || src_w <= 0.0 || src_h <= 0.0 || dst.is_empty() {
            return dst;
        }
        let scale = match self {
            Self::Contain => (dst.width / src_w).min(dst.height / src_h),
            Self::Cover => (dst.width / src_w).max(dst.height / src_h),
            Self::Fill => 1.0,
        };
        let (w, h) = (src_w * scale, src_h * scale);
        Rect::new(
            dst.x + (dst.width - w) * 0.5,
            dst.y + (dst.height - h) * 0.5,
            w,
            h,
        )
    }
}

/// Declarative textured image view referencing a GPU/software resource by `texture_id`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageView {
    pub texture_id: u64,
    pub width: f32,
    pub height: f32,
    pub fit: ImageFit,
}

impl ImageView {
    #[must_use]
    pub fn new(texture_id: u64, width: f32, height: f32) -> Self {
        Self {
            texture_id,
            width: width.max(1.0),
            height: height.max(1.0),
            fit: ImageFit::Contain,
        }
    }

    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }
}

impl View for ImageView {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let label = format!(
            "{},{:.1},{:.1},{}",
            self.texture_id,
            self.width,
            self.height,
            self.fit.as_str()
        );
        ViewNode {
            id,
            kind: "Image".into(),
            label: Some(label.into()),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

/// Creates a declarative [`ImageView`] for `texture_id` with intrinsic logical dimensions.
#[must_use]
pub fn image_view(texture_id: u64, width: f32, height: f32) -> ImageView {
    ImageView::new(texture_id, width, height)
}

/// Queues a dynamic RGBA8 bitmap (e.g. a QR code, chart, or `image::DynamicImage::into_rgba8()`)
/// for upload into the active renderer backend using a stable ID derived from the callsite.
///
/// Use [`rgba_image_id`] when rendering multiple dynamic images inside a loop.
#[track_caller]
#[must_use]
pub fn rgba_image(width: u32, height: u32, rgba: Vec<u8>) -> ImageView {
    use std::hash::{Hash, Hasher};
    let loc = std::panic::Location::caller();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    loc.file().hash(&mut h);
    loc.line().hash(&mut h);
    loc.column().hash(&mut h);
    let id = 1_000_000_000_u64.wrapping_add(h.finish() % 1_000_000_000);
    rgba_image_id(id, width, height, rgba)
}

/// Queues a dynamic RGBA8 bitmap with an explicit `texture_id` and returns a declarative
/// [`ImageView`]. Updates sharing the same `texture_id` coalesce cleanly before the next frame.
#[must_use]
pub fn rgba_image_id(texture_id: u64, width: u32, height: u32, rgba: Vec<u8>) -> ImageView {
    let _ = astra_render::submit_rgba_image(texture_id, width, height, rgba);
    ImageView::new(texture_id, width as f32, height as f32)
}

/// Decodes a serialized [`ImageView`] label (`"{texture_id},{width:.1},{height:.1},{fit}"`).
#[must_use]
pub fn decode_image_spec(raw: &str) -> Option<(u64, f32, f32, ImageFit)> {
    let mut parts = raw.split(',');
    let texture_id = parts.next()?.trim().parse::<u64>().ok()?;
    let width = parts.next()?.trim().parse::<f32>().ok()?;
    let height = parts.next()?.trim().parse::<f32>().ok()?;
    let fit = match parts.next()?.trim().to_ascii_lowercase().as_str() {
        "contain" => ImageFit::Contain,
        "cover" => ImageFit::Cover,
        "fill" => ImageFit::Fill,
        _ => return None,
    };
    Some((texture_id, width, height, fit))
}

/// Multi-column declarative grid layout container.
pub struct Grid {
    pub columns: usize,
    pub gap: f32,
    pub modifiers: ViewModifier,
    children: Vec<ViewNode>,
}

impl Grid {
    #[must_use]
    pub fn new(columns: usize, gap: f32) -> Self {
        Self {
            columns: columns.max(1),
            gap: gap.max(0.0),
            modifiers: ViewModifier::container(),
            children: Vec::new(),
        }
    }

    #[must_use]
    pub fn push(mut self, child: impl View) -> Self {
        let mut tmp_id = 10_000 + self.children.len() as u64;
        self.children.push(child.into_node(&mut tmp_id));
        self
    }
}

impl View for Grid {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let mut children = self.children;
        for child in &mut children {
            renumber_view_node(child, next_id);
        }
        ViewNode {
            id,
            kind: "Grid".into(),
            label: Some(self.columns.max(1).to_string().into()),
            spacing: self.gap.max(0.0),
            modifiers: self.modifiers,
            children,
        }
    }
}

/// Creates a declarative multi-column [`Grid`] container.
#[must_use]
pub fn grid(columns: usize, gap: f32) -> Grid {
    Grid::new(columns, gap)
}

/// Declarative multi-line editable text / code editor widget.
#[derive(Debug, Clone, PartialEq)]
pub struct TextEditor {
    pub placeholder: String,
    pub width: f32,
    pub height: f32,
}

impl TextEditor {
    #[must_use]
    pub fn new(placeholder: impl Into<String>, width: f32, height: f32) -> Self {
        Self {
            placeholder: placeholder.into(),
            width: width.max(1.0),
            height: height.max(1.0),
        }
    }
}

impl View for TextEditor {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        ViewNode {
            id,
            kind: "TextEditor".into(),
            label: Some(
                format!("{:.1},{:.1}|{}", self.width, self.height, self.placeholder).into(),
            ),
            spacing: 0.0,
            modifiers: ViewModifier::default(),
            children: Vec::new(),
        }
    }
}

/// Creates a declarative multi-line [`TextEditor`].
#[must_use]
pub fn text_editor(placeholder: impl Into<String>, width: f32, height: f32) -> TextEditor {
    TextEditor::new(placeholder, width, height)
}

/// Decodes a serialized [`TextEditor`] label (`"{width:.1},{height:.1}|{placeholder}"`).
#[must_use]
pub fn decode_editor_spec(raw: &str) -> (f32, f32, &str) {
    if let Some((dims, placeholder)) = raw.split_once('|') {
        if let Some((w_str, h_str)) = dims.split_once(',') {
            if let (Ok(w), Ok(h)) = (w_str.trim().parse::<f32>(), h_str.trim().parse::<f32>()) {
                return (w, h, placeholder);
            }
        }
        return (360.0, 160.0, placeholder);
    }
    (360.0, 160.0, raw)
}

mod editor;
pub use editor::paint_text_editor;
