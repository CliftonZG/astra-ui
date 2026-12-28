#![forbid(unsafe_code)]
//! Opt-in Jetpack Compose-inspired scoped composition locals, Material 3 `Surface` with
//! tonal elevation & `LocalContentColor` propagation, and multi-block `SelectionScope`
//! (`SelectionContainer` / `DisableSelection`) primitives.
//!
//! All APIs are pure safe Rust, thread-local where scoped, panic-safe via RAII guards,
//! and strictly opt-in with zero breaking changes to existing widgets.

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

/// Multi-block character selection range spanning from `(start_node, start_char)` to
/// `(end_node, end_char)` in character (Unicode scalar value) indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub start_node: u64,
    pub start_char: usize,
    pub end_node: u64,
    pub end_char: usize,
}

/// Single registered text block inside a [`SelectionScope`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionBlock {
    pub id: u64,
    pub text: String,
    pub selectable: bool,
}

/// Multi-block text selection coordinator inspired by Jetpack Compose `SelectionContainer`
/// and `DisableSelection`.
///
/// Tracks ordered text blocks, respects per-block `selectable` flags (skipping disabled
/// blocks during extraction and `select_all`), and performs Unicode-safe character slicing.
#[derive(Debug, Clone, Default)]
pub struct SelectionScope {
    blocks: Vec<SelectionBlock>,
    range: Option<SelectionRange>,
}

impl SelectionScope {
    /// Creates an empty [`SelectionScope`] with no registered blocks or active selection.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a text block in document order, or updates it in place if `id` is already
    /// registered.
    pub fn register_block(&mut self, id: u64, text: impl Into<String>, selectable: bool) {
        let text = text.into();
        if let Some(existing) = self.blocks.iter_mut().find(|b| b.id == id) {
            existing.text = text;
            existing.selectable = selectable;
        } else {
            self.blocks.push(SelectionBlock {
                id,
                text,
                selectable,
            });
        }
    }

    /// Sets the active [`SelectionRange`].
    pub fn set_range(&mut self, range: SelectionRange) {
        self.range = Some(range);
    }

    /// Returns the active [`SelectionRange`], if any.
    #[must_use]
    pub const fn range(&self) -> Option<SelectionRange> {
        self.range
    }

    /// Returns the registered blocks in document order.
    #[must_use]
    pub fn blocks(&self) -> &[SelectionBlock] {
        &self.blocks
    }

    /// Selects from the start of the first selectable block to the end of the last
    /// selectable block. Clears selection if no selectable blocks exist.
    pub fn select_all(&mut self) {
        let first = self.blocks.iter().find(|b| b.selectable);
        let last = self.blocks.iter().rev().find(|b| b.selectable);
        self.range = match (first, last) {
            (Some(f), Some(l)) => Some(SelectionRange {
                start_node: f.id,
                start_char: 0,
                end_node: l.id,
                end_char: l.text.chars().count(),
            }),
            _ => None,
        };
    }

    /// Clears the active selection while retaining registered blocks.
    pub fn clear(&mut self) {
        self.range = None;
    }

    /// Extracts the currently selected text across all selectable blocks in the active
    /// [`SelectionRange`], skipping any blocks with `selectable == false` and joining
    /// distinct blocks with `'\n'`.
    ///
    /// Handles both forward and backward (reverse-drag) ranges and clamps character
    /// offsets safely at Unicode scalar boundaries.
    #[must_use]
    pub fn selected_text(&self) -> String {
        let Some(range) = self.range else {
            return String::new();
        };

        let Some(start_idx) = self.blocks.iter().position(|b| b.id == range.start_node) else {
            return String::new();
        };
        let Some(end_idx) = self.blocks.iter().position(|b| b.id == range.end_node) else {
            return String::new();
        };

        let (lo_idx, lo_char, hi_idx, hi_char) = if start_idx < end_idx
            || (start_idx == end_idx && range.start_char <= range.end_char)
        {
            (start_idx, range.start_char, end_idx, range.end_char)
        } else {
            (end_idx, range.end_char, start_idx, range.start_char)
        };

        let mut parts: Vec<String> = Vec::new();
        for (idx, block) in self.blocks[lo_idx..=hi_idx].iter().enumerate() {
            if !block.selectable {
                continue;
            }
            let abs_idx = lo_idx + idx;
            let char_len = block.text.chars().count();

            let slice: String = if lo_idx == hi_idx {
                let s = lo_char.min(char_len);
                let e = hi_char.min(char_len);
                block.text.chars().skip(s).take(e.saturating_sub(s)).collect()
            } else if abs_idx == lo_idx {
                let s = lo_char.min(char_len);
                block.text.chars().skip(s).collect()
            } else if abs_idx == hi_idx {
                let e = hi_char.min(char_len);
                block.text.chars().take(e).collect()
            } else {
                block.text.clone()
            };

            parts.push(slice);
        }

        parts.join("\n")
    }
}

/// Returns `true` when the current builder call is inside an active [`selection_container`]
/// and not shadowed by [`disable_selection`].
#[must_use]
pub fn is_selection_enabled() -> bool {
    LOCAL_SELECTION_ENABLED.current()
}

/// Declarative `SelectionContainer` wrapper that enables text selection (`is_selection_enabled() == true`)
/// for all descendants built inside `child`.
#[must_use]
pub fn selection_container<V: View>(child: impl FnOnce() -> V) -> impl View {
    let child_node = LOCAL_SELECTION_ENABLED.provide(true, || {
        let mut temp_id = 10_000;
        child().into_node(&mut temp_id)
    });
    container(child_node)
}

/// Declarative `DisableSelection` wrapper that opts descendants built inside `child` out
/// of an enclosing [`selection_container`] (`is_selection_enabled() == false`).
#[must_use]
pub fn disable_selection<V: View>(child: impl FnOnce() -> V) -> impl View {
    let child_node = LOCAL_SELECTION_ENABLED.provide(false, || {
        let mut temp_id = 10_000;
        child().into_node(&mut temp_id)
    });
    container(child_node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_style_layout::Constraints;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    fn viewport() -> Constraints {
        Constraints {
            max_width: 960.0,
            max_height: 640.0,
        }
    }

    #[test]
    fn composition_local_nested_scoping_restores_previous_values() {
        let local_spacing = CompositionLocal::new(8.0_f32);
        let local_tag = CompositionLocal::new("root".to_string());

        assert_eq!(local_spacing.current(), 8.0);
        assert_eq!(local_spacing.try_current(), None);
        assert_eq!(local_spacing.depth(), 0);
        assert_eq!(local_tag.current(), "root");

        let result = local_spacing.provide(16.0, || {
            assert_eq!(local_spacing.current(), 16.0);
            assert_eq!(local_spacing.try_current(), Some(16.0));
            assert_eq!(local_spacing.depth(), 1);
            assert_eq!(local_tag.current(), "root");

            local_tag.provide("inner".to_string(), || {
                local_spacing.provide(24.0, || {
                    assert_eq!(local_spacing.current(), 24.0);
                    assert_eq!(local_spacing.depth(), 2);
                    assert_eq!(local_tag.current(), "inner");
                    42
                })
            })
        });

        assert_eq!(result, 42);
        assert_eq!(local_spacing.current(), 8.0);
        assert_eq!(local_spacing.depth(), 0);
        assert_eq!(local_tag.current(), "root");
        assert_eq!(local_tag.depth(), 0);
    }

    #[test]
    fn composition_local_panic_safety_pops_stack_on_unwind() {
        let local_val = CompositionLocal::new(10_i32);

        local_val.provide(20, || {
            assert_eq!(local_val.current(), 20);
            assert_eq!(local_val.depth(), 1);

            let panicked = catch_unwind(AssertUnwindSafe(|| {
                local_val.provide(99, || {
                    assert_eq!(local_val.current(), 99);
                    assert_eq!(local_val.depth(), 2);
                    panic!("simulated builder panic");
                });
            }));
            assert!(panicked.is_err());

            // RAII PopGuard must have popped 99 and restored 20.
            assert_eq!(local_val.current(), 20);
            assert_eq!(local_val.depth(), 1);
        });

        assert_eq!(local_val.current(), 10);
        assert_eq!(local_val.depth(), 0);
    }

    #[test]
    fn surface_propagates_local_content_color_to_themed_text() {
        let theme = ThemeTokens::dark();
        let custom_accent = Color::rgba(0.95, 0.45, 0.20, 1.0);
        let default_before = local_content_color();

        let view = surface(
            &theme,
            SurfaceConfig::new().content_color(custom_accent),
            || {
                assert_eq!(local_content_color(), custom_accent);
                themed_text("Inherited accent label")
            },
        );

        // Scope must be restored after `surface(...)` returns.
        assert_eq!(local_content_color(), default_before);

        let mut next_id = 1;
        let node = view.into_node(&mut next_id);
        assert_eq!(node.modifiers.foreground, Some(custom_accent.to_array()));
        assert_eq!(node.children.len(), 1);
        assert_eq!(
            node.children[0].modifiers.foreground,
            Some(custom_accent.to_array())
        );
    }

    #[test]
    fn tonal_elevation_shifts_surface_color_toward_tint() {
        let theme = ThemeTokens::dark();
        let base = theme.surface;
        let tint = theme.accent;

        // Non-positive and non-finite elevations leave color untouched.
        assert_eq!(tonal_elevation_color(base, tint, 0.0), base);
        assert_eq!(tonal_elevation_color(base, tint, -4.0), base);
        assert_eq!(tonal_elevation_color(base, tint, f32::NAN), base);

        let elev_1 = tonal_elevation_color(base, tint, 1.0);
        let elev_6 = tonal_elevation_color(base, tint, 6.0);
        let elev_12 = tonal_elevation_color(base, tint, 12.0);

        // Blue channel of `theme.accent` (0.91) is higher than `theme.surface` (0.18),
        // so higher tonal elevation must monotonically shift blue toward tint.
        assert!(elev_1.b > base.b);
        assert!(elev_6.b > elev_1.b);
        assert!(elev_12.b > elev_6.b);
        assert_eq!(elev_12.a, base.a);

        // Verify `surface(...)` applies the tonal elevation color to its background.
        let elevated_view = surface(
            &theme,
            SurfaceConfig::new().tonal_elevation(6.0),
            || themed_text("Elevated card"),
        );
        let mut next_id = 1;
        let node = elevated_view.into_node(&mut next_id);
        assert_eq!(node.modifiers.background, Some(elev_6.to_array()));
    }

    #[test]
    fn surface_config_builders_and_mount_render() {
        let theme = ThemeTokens::dark();
        let border_col = theme.accent;
        let cfg = SurfaceConfig::new()
            .tonal_elevation(3.0)
            .corner_radius(theme.radius_md())
            .border(1.5, border_col)
            .shadow_blur(12.0)
            .clip(true);

        let view = surface(&theme, cfg, || {
            col![6.0;
                themed_text("Surface Header").bold(),
                themed_text("Body copy inheriting content color"),
            ]
        });

        let mut next_id = 1;
        let node = view.into_node(&mut next_id);
        assert_eq!(node.modifiers.corner_radius, Some(theme.radius_md()));
        assert_eq!(node.modifiers.border, Some((1.5, border_col.to_array())));
        assert!(node.modifiers.shadow.is_some());
        assert_eq!(node.modifiers.shadow.unwrap().blur, 12.0);
        assert!(node.modifiers.clip);

        // Verify full mount & display list generation in AstraApp.
        let mut app = AstraApp::new(theme.clone(), StyleSheet::default());
        app.mount_and_render(node, viewport());
        assert!(!app.display_list().commands.is_empty());
    }

    #[test]
    fn selection_scope_multi_block_skips_disabled_blocks() {
        let mut scope = SelectionScope::new();
        scope.register_block(10, "Hello café", true);
        scope.register_block(20, "NON-SELECTABLE BADGE", false);
        scope.register_block(30, "World 🚀!", true);

        // `select_all` spans first to last selectable block and omits block 20.
        scope.select_all();
        assert_eq!(scope.selected_text(), "Hello café\nWorld 🚀!");

        // Partial cross-block range (including Unicode chars) skips disabled middle block.
        scope.set_range(SelectionRange {
            start_node: 10,
            start_char: 6,
            end_node: 30,
            end_char: 7,
        });
        assert_eq!(scope.selected_text(), "café\nWorld 🚀");

        // Reverse-order drag normalizes identically.
        scope.set_range(SelectionRange {
            start_node: 30,
            start_char: 7,
            end_node: 10,
            end_char: 6,
        });
        assert_eq!(scope.selected_text(), "café\nWorld 🚀");

        // Selecting solely within a disabled block yields empty string.
        scope.set_range(SelectionRange {
            start_node: 20,
            start_char: 0,
            end_node: 20,
            end_char: 5,
        });
        assert_eq!(scope.selected_text(), "");

        // `clear()` clears active selection without dropping registered blocks.
        scope.clear();
        assert_eq!(scope.range(), None);
        assert_eq!(scope.selected_text(), "");
        assert_eq!(scope.blocks().len(), 3);
    }

    #[test]
    fn selection_container_and_disable_selection_nesting() {
        assert!(!is_selection_enabled());

        let theme = ThemeTokens::dark();
        let tree = selection_container(|| {
            assert!(is_selection_enabled());
            col![4.0;
                themed_text("Selectable line 1"),
                disable_selection(|| {
                    assert!(!is_selection_enabled());
                    themed_text("Disabled button label")
                }),
                {
                    assert!(is_selection_enabled());
                    themed_text("Selectable line 2")
                },
            ]
        });

        assert!(!is_selection_enabled());

        let mut app = AstraApp::new(theme, StyleSheet::default());
        app.mount_and_render(tree, viewport());
        assert!(!app.display_list().commands.is_empty());
    }
}
