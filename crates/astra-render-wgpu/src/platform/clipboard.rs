//! Cross-platform native clipboard and mobile soft-keyboard ports.
//!
//! Apps call `ClipboardPort` / `SoftKeyboardPort` once in shared code with zero `#[cfg]` branches.
//! - **macOS**: reads/writes `NSPasteboard.generalPasteboard` (`public.utf8-plain-text`).
//! - **iOS**: reads/writes the system pasteboard through the iOS platform adapter.
//! - **Android**: reads/writes `ClipboardManager` and toggles `InputMethodManager` via JNI.
//! - **Other targets**: in-memory clipboard fallback and no-op keyboard port.

use astra_platform::{ClipboardPort, SoftKeyboardPort};

/// Native OS clipboard adapter selected automatically at compile time.
#[derive(Debug, Default)]
pub struct NativeClipboardPort {
    #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "ios")))]
    fallback: String,
}

impl NativeClipboardPort {
    /// Creates a new native clipboard adapter.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl ClipboardPort for NativeClipboardPort {
    fn read_text(&self) -> Option<String> {
        #[cfg(target_os = "macos")]
        {
            read_macos_pasteboard()
        }
        #[cfg(target_os = "android")]
        {
            read_android_clipboard().ok().flatten()
        }
        #[cfg(target_os = "ios")]
        {
            crate::platform::ios::clipboard::read_ios_clipboard()
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "ios")))]
        {
            if self.fallback.is_empty() {
                None
            } else {
                Some(self.fallback.clone())
            }
        }
    }

    fn write_text(&mut self, text: &str) {
        #[cfg(target_os = "macos")]
        {
            write_macos_pasteboard(text);
        }
        #[cfg(target_os = "android")]
        {
            let _ = write_android_clipboard(text);
        }
        #[cfg(target_os = "ios")]
        {
            crate::platform::ios::clipboard::write_ios_clipboard(text);
        }
        #[cfg(not(any(target_os = "macos", target_os = "android", target_os = "ios")))]
        {
            self.fallback = text.to_string();
        }
    }
}

/// Native OS virtual/soft keyboard controller (`InputMethodManager` on Android, no-op on desktop).
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeSoftKeyboardPort;

impl NativeSoftKeyboardPort {
    /// Creates a new native soft-keyboard controller.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl SoftKeyboardPort for NativeSoftKeyboardPort {
    fn show(&self) {
        #[cfg(target_os = "android")]
        {
            let _ = toggle_android_soft_keyboard(true);
        }
    }

    fn hide(&self) {
        #[cfg(target_os = "android")]
        {
            let _ = toggle_android_soft_keyboard(false);
        }
        #[cfg(target_os = "ios")]
        {
            crate::platform::ios::clipboard::hide_ios_soft_keyboard();
        }
    }
}

#[cfg(target_os = "macos")]
fn read_macos_pasteboard() -> Option<String> {
    use std::ffi::{c_char, c_void, CStr, CString};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg1: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_utf8: extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
            std::mem::transmute(objc_msgSend as *const c_void);

        let pb_cls = objc_getClass(c"NSPasteboard".as_ptr());
        let ns_str_cls = objc_getClass(c"NSString".as_ptr());
        if pb_cls.is_null() || ns_str_cls.is_null() {
            return None;
        }
        let pb = msg0(pb_cls, sel_registerName(c"generalPasteboard".as_ptr()));
        if pb.is_null() {
            return None;
        }
        let type_c = CString::new("public.utf8-plain-text").ok()?;
        let msg_cstr: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let pb_type = msg_cstr(
            ns_str_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            type_c.as_ptr(),
        );
        if pb_type.is_null() {
            return None;
        }
        let ns_val = msg1(pb, sel_registerName(c"stringForType:".as_ptr()), pb_type);
        if ns_val.is_null() {
            return None;
        }
        let ptr = msg_utf8(ns_val, sel_registerName(c"UTF8String".as_ptr()));
        if ptr.is_null() {
            return None;
        }
        CStr::from_ptr(ptr).to_str().ok().map(str::to_string)
    }
}

#[cfg(target_os = "macos")]
fn write_macos_pasteboard(text: &str) {
    use std::ffi::{c_char, c_void, CString};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let Ok(val_c) = CString::new(text) else {
        return;
    };
    let Ok(type_c) = CString::new("public.utf8-plain-text") else {
        return;
    };

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg0_i: extern "C" fn(*mut c_void, *mut c_void) -> isize =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_cstr: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg2_bool: extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> bool =
            std::mem::transmute(objc_msgSend as *const c_void);

        let pb_cls = objc_getClass(c"NSPasteboard".as_ptr());
        let ns_str_cls = objc_getClass(c"NSString".as_ptr());
        if pb_cls.is_null() || ns_str_cls.is_null() {
            return;
        }
        let pb = msg0(pb_cls, sel_registerName(c"generalPasteboard".as_ptr()));
        if pb.is_null() {
            return;
        }
        let sel_str = sel_registerName(c"stringWithUTF8String:".as_ptr());
        let ns_val = msg_cstr(ns_str_cls, sel_str, val_c.as_ptr());
        let ns_type = msg_cstr(ns_str_cls, sel_str, type_c.as_ptr());
        if ns_val.is_null() || ns_type.is_null() {
            return;
        }
        let _ = msg0_i(pb, sel_registerName(c"clearContents".as_ptr()));
        let _ = msg2_bool(
            pb,
            sel_registerName(c"setString:forType:".as_ptr()),
            ns_val,
            ns_type,
        );
    }
}

#[cfg(target_os = "android")]
fn read_android_clipboard() -> Result<Option<String>, jni::errors::Error> {
    use jni::objects::{JObject, JString, JValue};

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let svc = env.new_string("clipboard")?;
    let mgr = env
        .call_method(
            &activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&svc)],
        )?
        .l()?;
    if mgr.is_null() {
        return Ok(None);
    }
    let clip = env
        .call_method(&mgr, "getPrimaryClip", "()Landroid/content/ClipData;", &[])?
        .l()?;
    if clip.is_null() {
        return Ok(None);
    }
    let item = env
        .call_method(
            &clip,
            "getItemAt",
            "(I)Landroid/content/ClipData$Item;",
            &[JValue::Int(0)],
        )?
        .l()?;
    if item.is_null() {
        return Ok(None);
    }
    let cs = env
        .call_method(
            &item,
            "coerceToText",
            "(Landroid/content/Context;)Ljava/lang/CharSequence;",
            &[JValue::Object(&activity)],
        )?
        .l()?;
    if cs.is_null() {
        return Ok(None);
    }
    let jstr_obj = env
        .call_method(&cs, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    let jstr = JString::from(jstr_obj);
    let rust_str: String = env.get_string(&jstr)?.into();
    Ok(Some(rust_str))
}

#[cfg(target_os = "android")]
fn write_android_clipboard(text: &str) -> Result<(), jni::errors::Error> {
    use jni::objects::{JObject, JValue};

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let svc = env.new_string("clipboard")?;
    let mgr = env
        .call_method(
            &activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&svc)],
        )?
        .l()?;
    if mgr.is_null() {
        return Ok(());
    }
    let label = env.new_string("astra")?;
    let jtext = env.new_string(text)?;
    let clip_cls = env.find_class("android/content/ClipData")?;
    let clip = env
        .call_static_method(
            clip_cls,
            "newPlainText",
            "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
            &[JValue::Object(&label), JValue::Object(&jtext)],
        )?
        .l()?;
    let _ = env.call_method(
        &mgr,
        "setPrimaryClip",
        "(Landroid/content/ClipData;)V",
        &[JValue::Object(&clip)],
    );
    Ok(())
}

#[cfg(target_os = "android")]
fn toggle_android_soft_keyboard(show: bool) -> Result<(), jni::errors::Error> {
    use jni::objects::{JObject, JValue};

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let svc = env.new_string("input_method")?;
    let imm = env
        .call_method(
            &activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&svc)],
        )?
        .l()?;
    if imm.is_null() {
        return Ok(());
    }
    let window = env
        .call_method(&activity, "getWindow", "()Landroid/view/Window;", &[])?
        .l()?;
    if window.is_null() {
        return Ok(());
    }
    let decor = env
        .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
        .l()?;
    if decor.is_null() {
        return Ok(());
    }
    if show {
        let _ = env.call_method(
            &imm,
            "showSoftInput",
            "(Landroid/view/View;I)Z",
            &[JValue::Object(&decor), JValue::Int(0)],
        );
    } else {
        let token = env
            .call_method(&decor, "getWindowToken", "()Landroid/os/IBinder;", &[])?
            .l()?;
        if !token.is_null() {
            let _ = env.call_method(
                &imm,
                "hideSoftInputFromWindow",
                "(Landroid/os/IBinder;I)Z",
                &[JValue::Object(&token), JValue::Int(0)],
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_clipboard_and_soft_keyboard_are_safe() {
        let cb = NativeClipboardPort::new();
        let _ = cb.read_text();
        let kb = NativeSoftKeyboardPort::new();
        kb.show();
        kb.hide();
    }
}
