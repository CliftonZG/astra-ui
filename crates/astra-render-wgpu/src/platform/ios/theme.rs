//! iOS appearance reader via `UITraitCollection.currentTraitCollection`.

#[cfg(target_os = "ios")]
use astra_platform::{DynamicColorSource, SystemThemeSnapshot};

/// Reads the live iOS dark/light appearance (`UIUserInterfaceStyleDark = 2`).
#[cfg(target_os = "ios")]
#[must_use]
pub fn read_ios_snapshot() -> SystemThemeSnapshot {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let mut dark_mode = true;
    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_isize: extern "C" fn(*mut c_void, *mut c_void) -> isize =
            std::mem::transmute(objc_msgSend as *const c_void);

        let cls = objc_getClass(c"UITraitCollection".as_ptr());
        if !cls.is_null() {
            let traits = msg0(cls, sel_registerName(c"currentTraitCollection".as_ptr()));
            if !traits.is_null() {
                // UIUserInterfaceStyle: 0 = unspecified, 1 = light, 2 = dark
                let style = msg_isize(traits, sel_registerName(c"userInterfaceStyle".as_ptr()));
                if style == 1 {
                    dark_mode = false;
                } else if style == 2 {
                    dark_mode = true;
                }
            }
        }
    }

    SystemThemeSnapshot {
        dark_mode,
        contrast_level: 0.0,
        dynamic_color: DynamicColorSource::None,
    }
}
