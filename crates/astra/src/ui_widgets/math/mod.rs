//! Native math formulas. Enable the `math` feature, or use `knowledge` or `full`.
//!
//! ```
//! use astra::prelude::*;
//!
//! let equation = math(r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}").font_size(26.0);
//! assert!(equation.layout().is_ok());
//! let view = col![10.0; txt!("Quadratic formula"), equation];
//! ```

mod paint;

pub use oxitex_render::{self as renderer, oxitex, Error, Layout};
pub(crate) use paint::paint_in;
pub use paint::paint_layout;

use astra_widgets::{Text, View, ViewNode, WidgetKind};
use renderer::{Options, Style};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

/// A single OxiTeX formula. Malformed or unsupported input stays visible as
/// ordinary text while editing. Call [`Math::layout`] to inspect a diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub struct Math {
    source: String,
    options: Options,
}

/// Typeset a formula at 20 logical pixels. `$…$` and `\(…\)` select inline
/// style. Bare expressions, `$$…$$` and `\[…\]` use display style.
#[must_use]
pub fn math(source: impl Into<String>) -> Math {
    let source = source.into();
    let options = Options::for_source(&source, 20.0);
    Math { source, options }
}

impl Math {
    /// Use compact fractions and side limits, regardless of the source wrapper.
    #[must_use]
    pub fn inline(mut self) -> Self {
        self.options.style = Style::Inline;
        self
    }

    /// Use full-size fractions and stacked limits on large operators.
    #[must_use]
    pub fn display(mut self) -> Self {
        self.options.style = Style::Display;
        self
    }

    /// Root em size in logical pixels (8–512). Scripts scale with the math font.
    #[must_use]
    pub fn font_size(mut self, pixels: f32) -> Self {
        self.options.font_size = if pixels.is_finite() {
            pixels.clamp(8.0, 512.0)
        } else {
            20.0
        };
        self
    }

    /// Inspect the natural dimensions, spoken description, or error before mounting.
    pub fn layout(&self) -> Result<Arc<Layout>, Error> {
        typeset(&self.source, self.options)
    }
}

impl View for Math {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let mut node = Text::new(self.source)
            .font_size(self.options.font_size)
            .into_node(next_id);
        node.kind = WidgetKind::Math.as_str().into();
        node.modifiers.inline_math = self.options.style == Style::Inline;
        node
    }
}

// Layout, accessible names and paint may be requested separately. Cache only
// immutable geometry and diagnostics; colors and viewport positions stay local.
struct Cached {
    source: String,
    options: Options,
    result: Result<Arc<Layout>, Error>,
}

thread_local! {
    static FORMULAS: RefCell<VecDeque<Cached>> = const { RefCell::new(VecDeque::new()) };
}

fn typeset(source: &str, options: Options) -> Result<Arc<Layout>, Error> {
    FORMULAS.with_borrow_mut(|entries| {
        let hit = entries
            .iter()
            .position(|e| e.options == options && e.source == source);
        if let Some(entry) = hit.and_then(|i| entries.remove(i)) {
            let result = entry.result.clone();
            entries.push_front(entry);
            return result;
        }
        let result = renderer::layout(source, options).map(Arc::new);
        if source.len() <= 4096 && !result.as_ref().is_ok_and(|l| l.items.len() > 2048) {
            entries.truncate(63);
            entries.push_front(Cached {
                source: source.into(),
                options,
                result: result.clone(),
            });
        }
        result
    })
}

/// One logical pixel of breathing room allows for device-pixel snapping of ink.
pub(crate) struct Formula {
    layout: Arc<Layout>,
    pub width: f32,
    pub height: f32,
    top: f32,
}

impl Formula {
    pub(crate) fn for_node(node: &ViewNode, source: &str) -> Option<Self> {
        if node.kind != WidgetKind::Math.as_str() {
            return None;
        }
        let size = node.modifiers.font_size.unwrap_or(20.0);
        let style = if node.modifiers.inline_math {
            Style::Inline
        } else {
            Style::Display
        };
        let layout = typeset(
            source,
            Options {
                style,
                font_size: size,
            },
        )
        .ok()?;
        let above = layout.baseline.max(size * 0.8);
        let below = (layout.height - layout.baseline).max(size * 0.2);
        Some(Self {
            width: layout.width.ceil() + 2.0,
            height: (above + below).ceil() + 2.0,
            top: 1.0 + above - layout.baseline,
            layout,
        })
    }

    pub(crate) fn height_at(&self, width: f32) -> f32 {
        (self.height * (width / self.width).clamp(0.0, 1.0))
            .ceil()
            .max(1.0)
    }

    pub(crate) fn spoken(&self) -> &str {
        &self.layout.spoken
    }
}
