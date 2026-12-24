//! Live iOS `UIWindow.safeAreaInsets` reader (Dynamic Island, notch, and home indicator).

#[cfg(target_os = "ios")]
use astra_platform::SafeAreaInsets;

/// Reads live safe-area insets from the active iOS key window, falling back to `SafeAreaInsets::default_for(Ios)`.
#[cfg(target_os = "ios")]
#[must_use]
pub fn read_ios_safe_area() -> SafeAreaInsets {
    use astra_platform::PlatformKind;
    use std::ffi::{c_char, c_void};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct UIEdgeInsets {
        top: f64,
        left: f64,
        bottom: f64,
        right: f64,
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_insets: extern "C" fn(*mut c_void, *mut c_void) -> UIEdgeInsets =
            std::mem::transmute(objc_msgSend as *const c_void);

        let app_cls = objc_getClass(c"UIApplication".as_ptr());
        if !app_cls.is_null() {
            let app = msg0(app_cls, sel_registerName(c"sharedApplication".as_ptr()));
            if !app.is_null() {
                let win = msg0(app, sel_registerName(c"keyWindow".as_ptr()));
                if !win.is_null() {
                    let e = msg_insets(win, sel_registerName(c"safeAreaInsets".as_ptr()));
                    return SafeAreaInsets {
                        top: e.top.max(0.0) as f32,
                        right: e.right.max(0.0) as f32,
                        bottom: e.bottom.max(0.0) as f32,
                        left: e.left.max(0.0) as f32,
                    };
                }
            }
        }
    }

    SafeAreaInsets::default_for(PlatformKind::Ios)
}
