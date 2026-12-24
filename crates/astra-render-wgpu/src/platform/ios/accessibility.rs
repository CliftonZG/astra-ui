//! Native iOS VoiceOver announcement helper via `UIAccessibilityPostNotification`.

/// Posts a polite VoiceOver announcement on iOS.
#[cfg(target_os = "ios")]
pub fn post_ios_announcement(message: &str) {
    use std::ffi::{c_char, c_void, CString};

    let Ok(c_msg) = CString::new(message) else {
        return;
    };

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    #[link(name = "UIKit", kind = "framework")]
    extern "C" {
        static UIAccessibilityAnnouncementNotification: u32;
        fn UIAccessibilityPostNotification(notification: u32, argument: *mut c_void);
    }

    unsafe {
        let msg_cstr: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let ns_cls = objc_getClass(c"NSString".as_ptr());
        if ns_cls.is_null() {
            return;
        }
        let ns_str = msg_cstr(
            ns_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c_msg.as_ptr(),
        );
        if !ns_str.is_null() {
            UIAccessibilityPostNotification(UIAccessibilityAnnouncementNotification, ns_str);
        }
    }
}
