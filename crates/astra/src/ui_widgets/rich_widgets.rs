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
            modifiers: ViewModifier::default(),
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

const EDITOR_FONT: f32 = 13.0;
const EDITOR_LINE_H: f32 = 20.0;
const EDITOR_CHAR_W: f32 = EDITOR_FONT * 0.6;
const EDITOR_PAD_Y: f32 = 8.0;

struct EditorPaintCtx {
    rect_x: f32,
    fg: ColorRgba,
    accent: ColorRgba,
    gutter_w: f32,
    text_x: f32,
    text_w: f32,
}

impl EditorPaintCtx {
    fn new(rect: Rect, theme: &ThemeTokens) -> Self {
        let (gutter_w, pad_x) = (38.0_f32.min((rect.width * 0.25).max(0.0)), 8.0_f32);
        Self {
            rect_x: rect.x,
            fg: to_rgba(theme.foreground),
            accent: to_rgba(theme.accent),
            gutter_w,
            text_x: rect.x + gutter_w + pad_x,
            text_w: (rect.width - gutter_w - pad_x * 2.0).max(0.0),
        }
    }
}

fn push_mono(
    dl: &mut DisplayList,
    rect: Rect,
    text: String,
    font_size: f32,
    align: TextAlign,
    color: ColorRgba,
) {
    dl.push(DrawCommand::AlignedTextRun {
        rect,
        text,
        font_size,
        style: TextWeightStyle::Mono,
        align,
        color,
    });
}

/// Paints a clipped multi-line text editor with line-number gutter, selection highlights,
/// and focus caret into `dl`.
pub fn paint_text_editor(
    rect: Rect,
    placeholder: &str,
    state: Option<&EditableTextState>,
    focused: bool,
    theme: &ThemeTokens,
    dl: &mut DisplayList,
) {
    let ctx = EditorPaintCtx::new(rect, theme);
    dl.push(DrawCommand::RoundedRect {
        rect,
        radius: 8.0,
        color: to_rgba(theme.surface),
    });
    dl.push(DrawCommand::RoundedBorder {
        rect,
        radius: 8.0,
        width: if focused { 1.5 } else { 1.0 },
        color: if focused {
            ctx.accent
        } else {
            with_alpha(ctx.fg, 0.25)
        },
    });

    dl.push(DrawCommand::PushClip { rect });
    if ctx.gutter_w > 0.0 {
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(rect.x, rect.y, ctx.gutter_w, rect.height),
            color: with_alpha(ctx.fg, 0.04),
        });
        let sep_x = rect.x + ctx.gutter_w;
        dl.push(DrawCommand::Hairline {
            x0: sep_x,
            y0: rect.y,
            x1: sep_x,
            y1: rect.y + rect.height,
            color: with_alpha(ctx.fg, 0.12),
        });
    }

    let raw_text = state.map_or("", |s| s.text.as_str());
    let has_preedit = state
        .and_then(|s| s.ime_preedit.as_deref())
        .is_some_and(|p| !p.is_empty());

    if raw_text.is_empty() && !has_preedit {
        paint_gutter_number(rect.y + EDITOR_PAD_Y, 1, &ctx, dl);
        if !placeholder.is_empty() {
            let r = Rect::new(ctx.text_x, rect.y + EDITOR_PAD_Y, ctx.text_w, EDITOR_LINE_H);
            push_mono(
                dl,
                r,
                placeholder.to_owned(),
                EDITOR_FONT,
                TextAlign::Start,
                with_alpha(ctx.fg, 0.45),
            );
        }
    } else {
        let selection = state.and_then(EditableTextState::selected_range);
        let mut offset = 0usize;
        for (idx, line) in raw_text.split('\n').enumerate() {
            let (line_start, line_end) = (offset, offset + line.len());
            offset = line_end + 1;
            let y = rect.y + EDITOR_PAD_Y + idx as f32 * EDITOR_LINE_H;
            if y > rect.y + rect.height {
                break;
            }
            paint_gutter_number(y, idx + 1, &ctx, dl);
            if let Some(sel) = selection {
                paint_line_selection(line, (line_start, line_end), sel, y, &ctx, dl);
            }
            let text = line_with_preedit(line, line_start, line_end, state);
            if !text.is_empty() {
                push_mono(
                    dl,
                    Rect::new(ctx.text_x, y, ctx.text_w, EDITOR_LINE_H),
                    text,
                    EDITOR_FONT,
                    TextAlign::Start,
                    ctx.fg,
                );
            }
        }
    }

    if focused {
        let (caret_line, caret_col) = caret_line_col(state);
        let cy = rect.y + EDITOR_PAD_Y + caret_line as f32 * EDITOR_LINE_H + 2.0;
        if cy < rect.y + rect.height {
            dl.push(DrawCommand::FillRect {
                rect: Rect::new(
                    ctx.text_x + caret_col as f32 * EDITOR_CHAR_W,
                    cy,
                    1.5,
                    EDITOR_LINE_H - 4.0,
                ),
                color: ctx.accent,
            });
        }
    }
    dl.push(DrawCommand::PopClip);
}

fn paint_gutter_number(y: f32, line_num: usize, ctx: &EditorPaintCtx, dl: &mut DisplayList) {
    if ctx.gutter_w > 6.0 {
        let r = Rect::new(
            ctx.rect_x + 2.0,
            y,
            (ctx.gutter_w - 8.0).max(0.0),
            EDITOR_LINE_H,
        );
        push_mono(
            dl,
            r,
            line_num.to_string(),
            EDITOR_FONT - 1.5,
            TextAlign::End,
            with_alpha(ctx.fg, 0.42),
        );
    }
}

fn paint_line_selection(
    line: &str,
    line_span: (usize, usize),
    sel_span: (usize, usize),
    y: f32,
    ctx: &EditorPaintCtx,
    dl: &mut DisplayList,
) {
    let ((line_start, line_end), (sel_start, sel_end)) = (line_span, sel_span);
    if sel_end < line_start
        || sel_start > line_end
        || (sel_start == line_end && sel_end == line_end)
    {
        return;
    }
    let rel_start = sel_start.saturating_sub(line_start).min(line.len());
    let rel_end = sel_end.saturating_sub(line_start).min(line.len());
    let x0 = line.get(..rel_start).map_or(0, |s| s.chars().count()) as f32 * EDITOR_CHAR_W;
    let mut x1 = line.get(..rel_end).map_or(0, |s| s.chars().count()) as f32 * EDITOR_CHAR_W;
    if sel_end > line_end {
        x1 += EDITOR_CHAR_W * 0.6;
    }
    if x1 > x0 {
        dl.push(DrawCommand::FillRect {
            rect: Rect::new(ctx.text_x + x0, y + 1.0, x1 - x0, EDITOR_LINE_H - 2.0),
            color: with_alpha(ctx.accent, 0.32),
        });
    }
}

fn line_with_preedit(
    line: &str,
    line_start: usize,
    line_end: usize,
    state: Option<&EditableTextState>,
) -> String {
    let Some(ed) = state else {
        return line.to_owned();
    };
    let Some(pre) = ed.ime_preedit.as_deref().filter(|p| !p.is_empty()) else {
        return line.to_owned();
    };
    let cursor = ed.cursor.min(ed.text.len());
    if cursor >= line_start && cursor <= line_end {
        let rel = (cursor - line_start).min(line.len());
        if line.is_char_boundary(rel) {
            return format!("{}{}{}", &line[..rel], pre, &line[rel..]);
        }
    }
    line.to_owned()
}

fn caret_line_col(state: Option<&EditableTextState>) -> (usize, usize) {
    let Some(ed) = state else { return (0, 0) };
    let prefix = ed.text.get(..ed.cursor.min(ed.text.len())).unwrap_or("");
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
    (
        line,
        prefix.get(line_start..).map_or(0, |s| s.chars().count()),
    )
}
