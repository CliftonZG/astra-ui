#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose-inspired scoped composition locals, Material 3 `Surface` with
//! tonal elevation & `LocalContentColor` propagation, and multi-block `SelectionScope`
//! (`SelectionContainer` / `DisableSelection`) primitives.
//!
//! All APIs are pure safe Rust, thread-local where scoped, panic-safe via RAII guards,
//! and strictly opt-in with zero breaking changes to existing widgets.

mod selection;
pub use selection::*;


use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

use crate::prelude::*;
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{DropShadow, ViewId, ViewModifier, ViewNode};

static NEXT_LOCAL_ID: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// Per-thread scoped value stacks keyed by [`CompositionLocal`] unique id.
    static SCOPED_STACKS: RefCell<HashMap<u64, Vec<Box<dyn Any>>>> = RefCell::new(HashMap::new());
}

/// Panic-safe RAII guard that pops the top entry for `id` from `SCOPED_STACKS` on drop.
struct PopGuard {
    id: u64,
}

impl Drop for PopGuard {
    fn drop(&mut self) {
        let _ = SCOPED_STACKS.try_with(|stacks| {
            let mut map = stacks.borrow_mut();
            if let Some(stack) = map.get_mut(&self.id) {
                stack.pop();
                if stack.is_empty() {
                    map.remove(&self.id);
                }
            }
        });
    }
}

/// Thread-local scoped value provider inspired by Jetpack Compose `CompositionLocal`.
///
/// Values provided via [`Self::provide`] are visible to all code running within the
/// closure on the current thread (including nested builders) and are guaranteed to be
/// popped on both normal return and panic unwind.
#[derive(Debug, Clone)]
pub struct CompositionLocal<T: Clone + 'static> {
    id: u64,
    default: T,
}

impl<T: Clone + 'static> CompositionLocal<T> {
    /// Creates a new [`CompositionLocal`] with a fallback `default` value used whenever
    /// no active [`Self::provide`] scope is on the stack.
    #[must_use]
    pub fn new(default: T) -> Self {
        Self {
            id: NEXT_LOCAL_ID.fetch_add(1, Ordering::Relaxed),
            default,
        }
    }

    /// Pushes `value` onto this local's thread-local stack for the duration of `f`,
    /// returning `f`'s output and popping `value` even if `f` panics.
    pub fn provide<R>(&self, value: T, f: impl FnOnce() -> R) -> R {
        SCOPED_STACKS.with(|stacks| {
            stacks
                .borrow_mut()
                .entry(self.id)
                .or_default()
                .push(Box::new(value));
        });
        let _guard = PopGuard { id: self.id };
        f()
    }

    /// Returns the most recently provided value on the current thread, or the default
    /// value if no [`Self::provide`] scope is active.
    #[must_use]
    pub fn current(&self) -> T {
        self.try_current().unwrap_or_else(|| self.default.clone())
    }

    /// Returns `Some(value)` if a [`Self::provide`] scope is currently active on this
    /// thread, or `None` if falling back to the default.
    #[must_use]
    pub fn try_current(&self) -> Option<T> {
        SCOPED_STACKS.with(|stacks| {
            stacks
                .borrow()
                .get(&self.id)
                .and_then(|stack| stack.last())
                .and_then(|boxed| boxed.downcast_ref::<T>())
                .cloned()
        })
    }

    /// Returns the current nesting depth of active [`Self::provide`] scopes on this thread.
    #[must_use]
    pub fn depth(&self) -> usize {
        SCOPED_STACKS.with(|stacks| {
            stacks
                .borrow()
                .get(&self.id)
                .map_or(0, Vec::len)
        })
    }
}

/// Built-in `CompositionLocal` holding the ambient foreground content color
/// (Jetpack Compose `LocalContentColor` equivalent).
static LOCAL_CONTENT_COLOR: LazyLock<CompositionLocal<Color>> =
    LazyLock::new(|| CompositionLocal::new(ThemeTokens::dark().foreground));

/// Built-in `CompositionLocal` tracking whether text selection is enabled in the current subtree.
static LOCAL_SELECTION_ENABLED: LazyLock<CompositionLocal<bool>> =
    LazyLock::new(|| CompositionLocal::new(false));

/// Returns the currently active ambient content [`Color`] from `LocalContentColor`.
///
/// Defaults to `ThemeTokens::dark().foreground` when outside any [`provide_content_color`]
/// or [`surface`] scope.
#[must_use]
pub fn local_content_color() -> Color {
    LOCAL_CONTENT_COLOR.current()
}

/// Provides `color` as the active `LocalContentColor` for the duration of `f`.
///
/// Nested calls shadow outer values and restore them automatically on return or panic.
pub fn provide_content_color<R>(color: Color, f: impl FnOnce() -> R) -> R {
    LOCAL_CONTENT_COLOR.provide(color, f)
}

/// Creates a text view whose foreground color automatically inherits [`local_content_color()`].
#[must_use]
pub fn themed_text(content: &str) -> impl View {
    text(content).color(local_content_color())
}

/// Computes the Material 3 tonal elevation surface color by compositing `tint` over `base`
/// at an alpha derived from `elevation_dp`.
///
/// Follows Jetpack Compose's M3 `surfaceColorAtElevation` formula:
/// `alpha = ((4.5 * ln(elevation_dp + 1.0)) + 2.0) / 100.0` (clamped to `0.0..=1.0`).
/// Non-positive or non-finite elevations return `base` unchanged.
#[must_use]
pub fn tonal_elevation_color(base: Color, tint: Color, elevation_dp: f32) -> Color {
    if !elevation_dp.is_finite() || elevation_dp <= 0.0 {
        return base;
    }
    let alpha = ((4.5 * (elevation_dp + 1.0).ln() + 2.0) / 100.0).clamp(0.0, 1.0);
    let inv = 1.0 - alpha;
    Color::rgba(
        (base.r * inv + tint.r * alpha).clamp(0.0, 1.0),
        (base.g * inv + tint.g * alpha).clamp(0.0, 1.0),
        (base.b * inv + tint.b * alpha).clamp(0.0, 1.0),
        base.a,
    )
}

/// Configuration for a Material 3 / Jetpack Compose [`surface`] container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceConfig {
    /// Base background color (`None` defaults to `theme.surface`).
    pub color: Option<Color>,
    /// Ambient foreground content color provided to descendants (`None` defaults to `theme.foreground`).
    pub content_color: Option<Color>,
    /// Material 3 tonal elevation in logical dp (`0.0` = no tint shift).
    pub tonal_elevation: f32,
    /// Corner rounding radius in logical pixels.
    pub corner_radius: f32,
    /// Optional border stroke width in logical pixels (`<= 0.0` disables border).
    pub border_width: f32,
    /// Optional border stroke color (`None` defaults to `theme.border()` when `border_width > 0.0`).
    pub border_color: Option<Color>,
    /// Drop shadow blur radius in logical pixels (`<= 0.0` disables shadow).
    pub shadow_blur: f32,
    /// Whether child content is clipped to this surface's bounding box.
    pub clip: bool,
}

impl Default for SurfaceConfig {
    fn default() -> Self {
        Self {
            color: None,
            content_color: None,
            tonal_elevation: 0.0,
            corner_radius: 0.0,
            border_width: 0.0,
            border_color: None,
            shadow_blur: 0.0,
            clip: false,
        }
    }
}

impl SurfaceConfig {
    /// Creates a default [`SurfaceConfig`] with no elevation, border, shadow, or clipping.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the explicit base surface background color.
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets the explicit ambient content color propagated to descendants via `LocalContentColor`.
    #[must_use]
    pub const fn content_color(mut self, color: Color) -> Self {
        self.content_color = Some(color);
        self
    }

    /// Sets the Material 3 tonal elevation in logical dp.
    #[must_use]
    pub const fn tonal_elevation(mut self, dp: f32) -> Self {
        self.tonal_elevation = dp;
        self
    }

    /// Sets the corner radius in logical pixels.
    #[must_use]
    pub const fn corner_radius(mut self, radius: f32) -> Self {
        self.corner_radius = radius;
        self
    }

    /// Sets both border width and border color.
    #[must_use]
    pub const fn border(mut self, width: f32, color: Color) -> Self {
        self.border_width = width;
        self.border_color = Some(color);
        self
    }

    /// Sets the border stroke width in logical pixels.
    #[must_use]
    pub const fn border_width(mut self, width: f32) -> Self {
        self.border_width = width;
        self
    }

    /// Sets the border stroke color.
    #[must_use]
    pub const fn border_color(mut self, color: Color) -> Self {
        self.border_color = Some(color);
        self
    }

    /// Sets the drop shadow blur radius in logical pixels.
    #[must_use]
    pub const fn shadow_blur(mut self, blur: f32) -> Self {
        self.shadow_blur = blur;
        self
    }

    /// Controls whether children are clipped to this surface's bounds.
    #[must_use]
    pub const fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }
}

/// Internal view returned by [`surface`] that lowers to a standard `"Container"` [`ViewNode`]
/// so Astra's layout, background, border, shadow, and clip passes handle it uniformly.
struct SurfaceView {
    child: ViewNode,
    modifiers: ViewModifier,
}

impl View for SurfaceView {
    fn into_node(self, next_id: &mut u64) -> ViewNode {
        let id = ViewId(*next_id);
        *next_id += 1;
        let child = self.child.into_node(next_id);
        ViewNode {
            id,
            kind: "Container".into(),
            label: None,
            spacing: 0.0,
            modifiers: self.modifiers,
            children: vec![child],
        }
    }
}

/// Material 3 / Jetpack Compose `Surface`: computes tonal elevation tint over the surface
/// background, provides `content_color` to descendants via [`provide_content_color`], and
/// renders a decorated container with optional rounding, border, shadow, and clipping.
#[must_use]
pub fn surface<V: View>(
    theme: &ThemeTokens,
    cfg: SurfaceConfig,
    child: impl FnOnce() -> V,
) -> impl View {
    let base_bg = cfg.color.unwrap_or(theme.surface);
    let resolved_bg = tonal_elevation_color(base_bg, theme.accent, cfg.tonal_elevation);
    let resolved_content = cfg.content_color.unwrap_or(theme.foreground);

    // Build and lower the child inside `provide_content_color` so both eager builders
    // (like `themed_text`) and lazy `View::into_node` implementations observe the color.
    let child_node = provide_content_color(resolved_content, || {
        let mut temp_id = 10_000;
        child().into_node(&mut temp_id)
    });

    let mut modifiers = ViewModifier {
        background: Some(resolved_bg.to_array()),
        foreground: Some(resolved_content.to_array()),
        clip: cfg.clip,
        ..ViewModifier::default()
    };

    if cfg.corner_radius > 0.0 {
        modifiers.corner_radius = Some(cfg.corner_radius);
    }
    if cfg.border_width > 0.0 {
        let border_color = cfg.border_color.unwrap_or_else(|| theme.border());
        modifiers.border = Some((cfg.border_width, border_color.to_array()));
    }
    if cfg.shadow_blur > 0.0 {
        modifiers.shadow = Some(DropShadow {
            blur: cfg.shadow_blur,
            color: [0.0, 0.0, 0.0, 0.35],
        });
    }

    SurfaceView {
        child: child_node,
        modifiers,
    }
}


#[cfg(test)]
mod tests;
