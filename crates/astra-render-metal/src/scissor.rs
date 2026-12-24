//! Nested clip-rect stack mapped directly to Metal `MTLScissorRect` coordinates.

use astra_render::Rect;

/// Physical-pixel scissor rectangle matching `metal::MTLScissorRect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScissorBounds {
    pub x: u64,
    pub y: u64,
    pub width: u64,
    pub height: u64,
}

/// Stack of intersecting logical clip rectangles clamped to the physical drawable.
#[derive(Debug, Default)]
pub struct ClipStack {
    stack: Vec<Rect>,
}

impl ClipStack {
    /// Creates an empty clip stack.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes `rect`, intersecting it with the current top clip if present.
    pub fn push(&mut self, rect: Rect) {
        let next = if let Some(&top) = self.stack.last() {
            let x0 = top.x.max(rect.x);
            let y0 = top.y.max(rect.y);
            let x1 = (top.x + top.width).min(rect.x + rect.width);
            let y1 = (top.y + top.height).min(rect.y + rect.height);
            Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
        } else {
            rect
        };
        self.stack.push(next);
    }

    /// Pops the top clip rectangle.
    pub fn pop(&mut self) -> Option<Rect> {
        self.stack.pop()
    }

    /// Computes the active physical [`ScissorBounds`] scaled by `scale_factor` and clamped to
    /// `(drawable_w, drawable_h)`. Returns `None` if the clipped area is completely empty.
    #[must_use]
    pub fn active_scissor(
        &self,
        scale_factor: f32,
        drawable_w: u64,
        drawable_h: u64,
    ) -> Option<ScissorBounds> {
        let Some(&top) = self.stack.last() else {
            return Some(ScissorBounds {
                x: 0,
                y: 0,
                width: drawable_w,
                height: drawable_h,
            });
        };
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        let x0 = (top.x * scale).floor().max(0.0) as u64;
        let y0 = (top.y * scale).floor().max(0.0) as u64;
        let x1 = ((top.x + top.width) * scale).ceil().max(0.0) as u64;
        let y1 = ((top.y + top.height) * scale).ceil().max(0.0) as u64;
        let x0 = x0.min(drawable_w);
        let y0 = y0.min(drawable_h);
        let x1 = x1.min(drawable_w);
        let y1 = y1.min(drawable_h);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(ScissorBounds {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        })
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn apply_scissor(encoder: &metal::RenderCommandEncoderRef, bounds: ScissorBounds) {
    encoder.set_scissor_rect(metal::MTLScissorRect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_stack_intersects_nested_rects_and_clamps_to_drawable() {
        let mut clips = ClipStack::new();
        assert_eq!(
            clips.active_scissor(2.0, 1000, 800),
            Some(ScissorBounds {
                x: 0,
                y: 0,
                width: 1000,
                height: 800,
            })
        );

        clips.push(Rect::new(10.0, 20.0, 200.0, 100.0));
        clips.push(Rect::new(50.0, 40.0, 300.0, 200.0));
        assert_eq!(
            clips.active_scissor(2.0, 1000, 800),
            Some(ScissorBounds {
                x: 100,
                y: 80,
                width: 320,
                height: 160,
            })
        );

        clips.push(Rect::new(900.0, 900.0, 50.0, 50.0));
        assert_eq!(clips.active_scissor(2.0, 1000, 800), None);
        clips.pop();
        assert!(clips.active_scissor(2.0, 1000, 800).is_some());
    }
}
