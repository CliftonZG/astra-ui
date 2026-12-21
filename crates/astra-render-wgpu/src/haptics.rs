//! Cross-platform native haptic actuator implementation behind [`astra_platform::HapticPort`].
//!
//! Apps call `haptics.trigger(HapticStyle::...)` once in shared code with zero `#[cfg]` branches.
//! - **macOS**: triggers `NSHapticFeedbackManager.defaultPerformer` (Force Touch trackpad).
//! - **Android**: invokes `Vibrator.vibrate(VibrationEffect.createOneShot(...))` via JNI.
//! - **Other targets**: safe no-op until platform bridges are added.

use astra_platform::{HapticPort, HapticStyle};

/// Native OS haptic feedback adapter selected automatically at compile time.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeHapticPort;

impl HapticPort for NativeHapticPort {
    fn trigger(&self, style: HapticStyle) {
        trigger_native(style);
    }
}

#[cfg(target_os = "macos")]
fn trigger_native(style: HapticStyle) {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    // NSHapticFeedbackPattern: Generic = 0, Alignment = 1, LevelChange = 2
    let pattern: isize = match style {
        HapticStyle::Selection | HapticStyle::Light => 1,
        HapticStyle::Medium | HapticStyle::Success => 0,
        HapticStyle::Heavy | HapticStyle::Warning | HapticStyle::Error => 2,
    };
    // NSHapticFeedbackPerformanceTimeNow = 1
    let now: usize = 1;

    unsafe {
        let cls = objc_getClass(c"NSHapticFeedbackManager".as_ptr());
        if cls.is_null() {
            return;
        }
        let sel_default = sel_registerName(c"defaultPerformer".as_ptr());
        let get_performer: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let performer = get_performer(cls, sel_default);
        if performer.is_null() {
            return;
        }
        let sel_perform = sel_registerName(c"performFeedbackPattern:performanceTime:".as_ptr());
        let perform: extern "C" fn(*mut c_void, *mut c_void, isize, usize) =
            std::mem::transmute(objc_msgSend as *const c_void);
        perform(performer, sel_perform, pattern, now);
    }
}

#[cfg(target_os = "android")]
fn trigger_native(style: HapticStyle) {
    let (ms, amp): (i64, i32) = match style {
        HapticStyle::Selection => (8, 80),
        HapticStyle::Light => (12, 100),
        HapticStyle::Medium => (18, 150),
        HapticStyle::Heavy => (28, 220),
        HapticStyle::Success => (15, 140),
        HapticStyle::Warning => (22, 180),
        HapticStyle::Error => (35, 255),
    };
    let _ = trigger_android_vibrator(ms, amp);
}

#[cfg(target_os = "android")]
fn trigger_android_vibrator(ms: i64, amp: i32) -> Result<(), jni::errors::Error> {
    use jni::objects::{JObject, JValue};

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }?;
    let mut env = vm.attach_current_thread()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let service_name = env.new_string("vibrator")?;
    let vibrator = env
        .call_method(
            &activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&service_name)],
        )?
        .l()?;
    if vibrator.is_null() {
        return Ok(());
    }

    let effect_cls = env.find_class("android/os/VibrationEffect")?;
    let effect = env
        .call_static_method(
            effect_cls,
            "createOneShot",
            "(JI)Landroid/os/VibrationEffect;",
            &[JValue::Long(ms), JValue::Int(amp)],
        )?
        .l()?;
    let _ = env.call_method(
        &vibrator,
        "vibrate",
        "(Landroid/os/VibrationEffect;)V",
        &[JValue::Object(&effect)],
    );
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "android")))]
fn trigger_native(_style: HapticStyle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_haptic_port_implements_trait_safely() {
        let port = NativeHapticPort;
        for style in [
            HapticStyle::Light,
            HapticStyle::Medium,
            HapticStyle::Heavy,
            HapticStyle::Selection,
            HapticStyle::Success,
            HapticStyle::Warning,
            HapticStyle::Error,
        ] {
            port.trigger(style);
        }
    }
}
