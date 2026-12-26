//! Platform window chrome and cursor helpers for `winit` windows.
//!
//! Provides macOS unified transparent titlebar configuration and a lightweight
//! cursor enum that maps onto [`winit::window::CursorIcon`] without coupling
//! directly to upstream `astra_render::CursorStyle` while submodules sync.

use winit::window::{CursorIcon, Window, WindowAttributes};

/// Basic cursor shapes supported by the window chrome helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromeCursor {
    #[default]
    Default,
    Pointer,
    Text,
    Move,
    Grab,
    Grabbing,
    ResizeHorizontal,
    ResizeVertical,
    Crosshair,
    NotAllowed,
    Wait,
}

impl ChromeCursor {
    /// Converts this cursor kind into a [`winit::window::CursorIcon`].
    #[must_use]
    pub const fn to_cursor_icon(self) -> CursorIcon {
        match self {
            Self::Default => CursorIcon::Default,
            Self::Pointer => CursorIcon::Pointer,
            Self::Text => CursorIcon::Text,
            Self::Move => CursorIcon::Move,
            Self::Grab => CursorIcon::Grab,
            Self::Grabbing => CursorIcon::Grabbing,
            Self::ResizeHorizontal => CursorIcon::EwResize,
            Self::ResizeVertical => CursorIcon::NsResize,
            Self::Crosshair => CursorIcon::Crosshair,
            Self::NotAllowed => CursorIcon::NotAllowed,
            Self::Wait => CursorIcon::Wait,
        }
    }
}

impl From<ChromeCursor> for CursorIcon {
    fn from(cursor: ChromeCursor) -> Self {
        cursor.to_cursor_icon()
    }
}

/// Applies macOS unified titlebar styling (transparent titlebar, full-size content
/// view, hidden title text) to `attrs`. No-op on non-macOS targets.
#[must_use]
pub fn apply_unified_titlebar(attrs: WindowAttributes) -> WindowAttributes {
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;
        attrs
            .with_titlebar_transparent(true)
            .with_fullsize_content_view(true)
            .with_title_hidden(true)
    }
    #[cfg(not(target_os = "macos"))]
    {
        attrs
    }
}

/// Installs a native AppKit `NSVisualEffectView` (`BehindWindow` blending, follows window active
/// state) behind the window's content subviews so translucent glass/clear-alpha surfaces reveal
/// real OS desktop vibrancy. No-op on non-macOS targets.
pub fn install_macos_vibrancy(window: &Window) {
    #[cfg(target_os = "macos")]
    install_macos_vibrancy_inner(window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

#[cfg(target_os = "macos")]
fn install_macos_vibrancy_inner(window: &Window) {
    use std::ffi::{c_char, c_void};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    let ns_view = appkit.ns_view.as_ptr().cast::<c_void>();
    if ns_view.is_null() {
        return;
    }

    type Id = *mut c_void;
    type Sel = *mut c_void;
    type Cls = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        origin: NSPoint,
        size: NSSize,
    }

    #[link(name = "objc", kind = "dylib")]
    #[link(name = "AppKit", kind = "framework")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Cls;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }

    unsafe {
        let msg_id_0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
        let msg_init_frame: extern "C" fn(Id, Sel, NSRect) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_set_isize: extern "C" fn(Id, Sel, isize) =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_set_usize: extern "C" fn(Id, Sel, usize) =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_set_bool: extern "C" fn(Id, Sel, bool) =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_bounds: extern "C" fn(Id, Sel) -> NSRect =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_add_subview: extern "C" fn(Id, Sel, Id, isize, Id) =
            std::mem::transmute(objc_msgSend as *const ());

        let effect_cls = objc_getClass(c"NSVisualEffectView".as_ptr());
        if effect_cls.is_null() {
            return;
        }
        let ns_window = msg_id_0(ns_view, sel_registerName(c"window".as_ptr()));
        if ns_window.is_null() {
            return;
        }
        let content_view = msg_id_0(ns_window, sel_registerName(c"contentView".as_ptr()));
        if content_view.is_null() {
            return;
        }

        let superview = msg_id_0(content_view, sel_registerName(c"superview".as_ptr()));
        let (host, bounds, relative_to) = if !superview.is_null() {
            (
                superview,
                msg_bounds(content_view, sel_registerName(c"frame".as_ptr())),
                content_view,
            )
        } else {
            // Fallback when there is no frame superview (unlikely on macOS AppKit windows).
            (
                content_view,
                msg_bounds(content_view, sel_registerName(c"bounds".as_ptr())),
                std::ptr::null_mut(),
            )
        };
        let effect = msg_init_frame(
            msg_id_0(effect_cls, sel_registerName(c"alloc".as_ptr())),
            sel_registerName(c"initWithFrame:".as_ptr()),
            bounds,
        );
        if effect.is_null() {
            return;
        }
        // NSVisualEffectMaterialUnderWindowBackground (21), BehindWindow (0), FollowsWindowActiveState (0).
        msg_set_isize(effect, sel_registerName(c"setMaterial:".as_ptr()), 21);
        msg_set_isize(effect, sel_registerName(c"setBlendingMode:".as_ptr()), 0);
        msg_set_isize(effect, sel_registerName(c"setState:".as_ptr()), 0);
        // NSViewWidthSizable (2) | NSViewHeightSizable (16) = 18.
        msg_set_usize(effect, sel_registerName(c"setAutoresizingMask:".as_ptr()), 18);
        msg_set_bool(ns_window, sel_registerName(c"setOpaque:".as_ptr()), false);
        // Match AppKit Liquid Glass: clear window background so NSVisualEffectView shows through.
        if let Some(ns_color_cls) = Some(objc_getClass(c"NSColor".as_ptr())).filter(|c| !c.is_null())
        {
            let clear = msg_id_0(ns_color_cls, sel_registerName(c"clearColor".as_ptr()));
            if !clear.is_null() {
                let msg_set_id: extern "C" fn(Id, Sel, Id) =
                    std::mem::transmute(objc_msgSend as *const ());
                msg_set_id(
                    ns_window,
                    sel_registerName(c"setBackgroundColor:".as_ptr()),
                    clear,
                );
            }
        }
        // Ensure any hosting CALayer/CAMetalLayer on `ns_view` permits alpha compositing.
        let layer = msg_id_0(ns_view, sel_registerName(c"layer".as_ptr()));
        if !layer.is_null() {
            msg_set_bool(layer, sel_registerName(c"setOpaque:".as_ptr()), false);
        }
        // Insert strictly BELOW `contentView` inside `NSThemeFrame` so `CAMetalLayer` renders on top.
        msg_add_subview(
            host,
            sel_registerName(c"addSubview:positioned:relativeTo:".as_ptr()),
            effect,
            -1,
            relative_to,
        );
    }
}

/// Applies a cursor style to the given `winit` window.
pub fn apply_cursor_style(window: &Window, cursor: impl Into<CursorIcon>) {
    window.set_cursor(cursor.into());
}

static FULLSCREEN_TRANSITIONING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Returns `true` while macOS is executing a native Fullscreen Space transition.
///
/// Calling `CAMetalLayer::nextDrawable` (`wgpu::Surface::get_current_texture`) during
/// this window stalls the AppKit main thread for Metal's 1.0-second timeout.
#[must_use]
pub fn is_in_fullscreen_transition() -> bool {
    FULLSCREEN_TRANSITIONING.load(std::sync::atomic::Ordering::Acquire)
}

/// Subscribes to macOS `NSWindow` fullscreen transition notifications on the local
/// `CFNotificationCenter` so render loops can skip `get_current_texture()` while
/// WindowServer holds the compositor drawable pool, then wakes via `on_finish`.
pub fn install_fullscreen_transition_observer(on_finish: impl Fn() + Send + Sync + 'static) {
    install_fullscreen_observer_inner(Box::new(on_finish));
}

#[cfg(target_os = "macos")]
fn install_fullscreen_observer_inner(on_finish: Box<dyn Fn() + Send + Sync + 'static>) {
    use std::ffi::{c_char, c_void};
    use std::sync::atomic::Ordering;
    use std::sync::OnceLock;

    static CALLBACK: OnceLock<Box<dyn Fn() + Send + Sync + 'static>> = OnceLock::new();
    let _ = CALLBACK.set(on_finish);

    type Id = *mut c_void;
    type Sel = *mut c_void;
    type Cls = *mut c_void;
    type Imp = extern "C" fn(Id, Sel, Id);

    #[link(name = "objc", kind = "dylib")]
    #[link(name = "Foundation", kind = "framework")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Cls;
        fn objc_allocateClassPair(superclass: Cls, name: *const c_char, extra_bytes: usize) -> Cls;
        fn objc_registerClassPair(cls: Cls);
        fn class_addMethod(cls: Cls, sel: Sel, imp: Imp, types: *const c_char) -> bool;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
    }

    extern "C" fn on_begin(_this: Id, _cmd: Sel, _notif: Id) {
        FULLSCREEN_TRANSITIONING.store(true, Ordering::Release);
    }

    extern "C" fn on_end(_this: Id, _cmd: Sel, _notif: Id) {
        FULLSCREEN_TRANSITIONING.store(false, Ordering::Release);
        if let Some(cb) = CALLBACK.get() {
            cb();
        }
    }

    // `NSWindow*FullScreenNotification` is posted on Cocoa's `[NSNotificationCenter defaultCenter]`
    // (NOT CoreFoundation's `CFNotificationCenterGetLocalCenter()`).
    static INSTALLED: OnceLock<()> = OnceLock::new();
    INSTALLED.get_or_init(|| unsafe {
        let msg_id_0: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
        let msg_str: extern "C" fn(Id, Sel, *const c_char) -> Id =
            std::mem::transmute(objc_msgSend as *const ());
        let msg_add_obs: extern "C" fn(Id, Sel, Id, Sel, Id, Id) =
            std::mem::transmute(objc_msgSend as *const ());

        let ns_object = objc_getClass(c"NSObject".as_ptr());
        let ns_center_cls = objc_getClass(c"NSNotificationCenter".as_ptr());
        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        if ns_object.is_null() || ns_center_cls.is_null() || ns_string_cls.is_null() {
            return;
        }

        let obs_cls_name = c"AstraFullscreenObserver";
        let mut obs_cls = objc_getClass(obs_cls_name.as_ptr());
        let sel_begin = sel_registerName(c"astraOnWillFS:".as_ptr());
        let sel_end = sel_registerName(c"astraOnDidFS:".as_ptr());
        if obs_cls.is_null() {
            obs_cls = objc_allocateClassPair(ns_object, obs_cls_name.as_ptr(), 0);
            if obs_cls.is_null() {
                return;
            }
            let _ = class_addMethod(obs_cls, sel_begin, on_begin, c"v@:@".as_ptr());
            let _ = class_addMethod(obs_cls, sel_end, on_end, c"v@:@".as_ptr());
            objc_registerClassPair(obs_cls);
        }

        let obs = msg_id_0(msg_id_0(obs_cls, sel_registerName(c"alloc".as_ptr())), sel_registerName(c"init".as_ptr()));
        let center = msg_id_0(ns_center_cls, sel_registerName(c"defaultCenter".as_ptr()));
        let sel_str = sel_registerName(c"stringWithUTF8String:".as_ptr());
        let sel_add = sel_registerName(c"addObserver:selector:name:object:".as_ptr());
        if obs.is_null() || center.is_null() {
            return;
        }

        for name in [
            c"NSWindowWillEnterFullScreenNotification",
            c"NSWindowWillExitFullScreenNotification",
        ] {
            let ns_name = msg_str(ns_string_cls, sel_str, name.as_ptr());
            if !ns_name.is_null() {
                msg_add_obs(center, sel_add, obs, sel_begin, ns_name, std::ptr::null_mut());
            }
        }
        for name in [
            c"NSWindowDidEnterFullScreenNotification",
            c"NSWindowDidExitFullScreenNotification",
            c"NSWindowDidFailToEnterFullScreenNotification",
            c"NSWindowDidFailToExitFullScreenNotification",
        ] {
            let ns_name = msg_str(ns_string_cls, sel_str, name.as_ptr());
            if !ns_name.is_null() {
                msg_add_obs(center, sel_add, obs, sel_end, ns_name, std::ptr::null_mut());
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn install_fullscreen_observer_inner(_on_finish: Box<dyn Fn() + Send + Sync + 'static>) {}

/// Returns `true` when AppKit's current event is a trackpad scroll momentum event
/// (`NSEvent.momentumPhase != NSEventPhaseNone`), letting scroll hosts distinguish real finger
/// drags from post-release inertia despite `winit-0.30` collapsing both into `TouchPhase::Started`.
///
/// Always returns `false` on non-macOS targets or when there is no active scroll event.
#[must_use]
pub fn macos_current_event_is_momentum() -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};

        type Id = *mut c_void;
        type Sel = *mut c_void;
        type Cls = *mut c_void;

        #[link(name = "objc", kind = "dylib")]
        #[link(name = "AppKit", kind = "framework")]
        extern "C" {
            fn objc_getClass(name: *const c_char) -> Cls;
            fn sel_registerName(name: *const c_char) -> Sel;
            fn objc_msgSend();
        }

        unsafe {
            let msg_id_0: extern "C" fn(Id, Sel) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_usize_0: extern "C" fn(Id, Sel) -> usize =
                std::mem::transmute(objc_msgSend as *const ());
            let app_cls = objc_getClass(c"NSApplication".as_ptr());
            if app_cls.is_null() {
                return false;
            }
            let ns_app = msg_id_0(app_cls, sel_registerName(c"sharedApplication".as_ptr()));
            if ns_app.is_null() {
                return false;
            }
            let event = msg_id_0(ns_app, sel_registerName(c"currentEvent".as_ptr()));
            if event.is_null() {
                return false;
            }
            // NSEventTypeScrollWheel == 22
            if msg_usize_0(event, sel_registerName(c"type".as_ptr())) != 22 {
                return false;
            }
            msg_usize_0(event, sel_registerName(c"momentumPhase".as_ptr())) != 0
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_cursor_maps_to_winit_icons() {
        assert_eq!(CursorIcon::from(ChromeCursor::Default), CursorIcon::Default);
        assert_eq!(CursorIcon::from(ChromeCursor::Pointer), CursorIcon::Pointer);
        assert_eq!(CursorIcon::from(ChromeCursor::Text), CursorIcon::Text);
        assert_eq!(
            CursorIcon::from(ChromeCursor::ResizeHorizontal),
            CursorIcon::EwResize
        );
        assert_eq!(
            CursorIcon::from(ChromeCursor::ResizeVertical),
            CursorIcon::NsResize
        );
        assert_eq!(
            CursorIcon::from(ChromeCursor::NotAllowed),
            CursorIcon::NotAllowed
        );
    }
}
