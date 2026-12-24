//! Native iOS clipboard via `UIPasteboard.generalPasteboard`.

/// Reads plain UTF-8 text from `UIPasteboard.generalPasteboard`, if present.
#[cfg(target_os = "ios")]
#[must_use]
pub fn read_ios_clipboard() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_utf8: extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
            std::mem::transmute(objc_msgSend as *const c_void);

        let cls = objc_getClass(c"UIPasteboard".as_ptr());
        if cls.is_null() {
            return None;
        }
        let pb = msg0(cls, sel_registerName(c"generalPasteboard".as_ptr()));
        if pb.is_null() {
            return None;
        }
        let ns_str = msg0(pb, sel_registerName(c"string".as_ptr()));
        if ns_str.is_null() {
            return None;
        }
        let ptr = msg_utf8(ns_str, sel_registerName(c"UTF8String".as_ptr()));
        if ptr.is_null() {
            return None;
        }
        CStr::from_ptr(ptr).to_str().ok().map(str::to_owned)
    }
}

/// Writes plain UTF-8 text to `UIPasteboard.generalPasteboard`.
#[cfg(target_os = "ios")]
pub fn write_ios_clipboard(text: &str) {
    use std::ffi::{c_char, c_void, CString};

    let Ok(c_text) = CString::new(text) else {
        return;
    };

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_cstr: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_set: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const c_void);

        let pb_cls = objc_getClass(c"UIPasteboard".as_ptr());
        let ns_cls = objc_getClass(c"NSString".as_ptr());
        if pb_cls.is_null() || ns_cls.is_null() {
            return;
        }
        let pb = msg0(pb_cls, sel_registerName(c"generalPasteboard".as_ptr()));
        let ns_str = msg_cstr(
            ns_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c_text.as_ptr(),
        );
        if !pb.is_null() && !ns_str.is_null() {
            msg_set(pb, sel_registerName(c"setString:".as_ptr()), ns_str);
        }
    }
}

/// Dismisses the active iOS soft keyboard via `resignFirstResponder`.
#[cfg(target_os = "ios")]
pub fn hide_ios_soft_keyboard() {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_send_action: extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
        ) -> bool = std::mem::transmute(objc_msgSend as *const c_void);

        let app_cls = objc_getClass(c"UIApplication".as_ptr());
        if app_cls.is_null() {
            return;
        }
        let app = msg0(app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        if !app.is_null() {
            let _ = msg_send_action(
                app,
                sel_registerName(c"sendAction:to:from:forEvent:".as_ptr()),
                sel_registerName(c"resignFirstResponder".as_ptr()),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
    }
}
