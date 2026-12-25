//! iOS tactile feedback via `UIImpactFeedbackGenerator`, `UISelectionFeedbackGenerator`,
//! and `UINotificationFeedbackGenerator`.

#[cfg(target_os = "ios")]
use astra_platform::{HapticEffect, HapticPolicy, HapticStyle};

/// Triggers a native iOS haptic feedback generator for `effect`.
#[cfg(target_os = "ios")]
pub fn play_ios_haptic(effect: &HapticEffect, policy: HapticPolicy) {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let style = match effect {
        HapticEffect::Semantic(s) => *s,
        HapticEffect::Pulse { intensity, .. } => {
            let v = policy.effective_intensity(*intensity);
            if v <= 0.0 {
                return;
            }
            if v < 0.35 {
                HapticStyle::Light
            } else if v < 0.7 {
                HapticStyle::Medium
            } else {
                HapticStyle::Heavy
            }
        }
        HapticEffect::Waveform { .. } => HapticStyle::Medium,
        HapticEffect::Custom { .. } => HapticStyle::Light,
    };

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_void: extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_isize_ret: extern "C" fn(*mut c_void, *mut c_void, isize) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_isize_void: extern "C" fn(*mut c_void, *mut c_void, isize) =
            std::mem::transmute(objc_msgSend as *const c_void);

        let sel_alloc = sel_registerName(c"alloc".as_ptr());
        let sel_init = sel_registerName(c"init".as_ptr());
        let sel_release = sel_registerName(c"release".as_ptr());

        match style {
            HapticStyle::Selection => {
                let cls = objc_getClass(c"UISelectionFeedbackGenerator".as_ptr());
                if !cls.is_null() {
                    let obj = msg0(msg0(cls, sel_alloc), sel_init);
                    if !obj.is_null() {
                        msg_void(obj, sel_registerName(c"selectionChanged".as_ptr()));
                        msg_void(obj, sel_release);
                    }
                }
            }
            HapticStyle::Success | HapticStyle::Warning | HapticStyle::Error => {
                let cls = objc_getClass(c"UINotificationFeedbackGenerator".as_ptr());
                if !cls.is_null() {
                    let obj = msg0(msg0(cls, sel_alloc), sel_init);
                    if !obj.is_null() {
                        // UINotificationFeedbackType: 0 = Success, 1 = Warning, 2 = Error
                        let kind = match style {
                            HapticStyle::Success => 0,
                            HapticStyle::Warning => 1,
                            _ => 2,
                        };
                        msg_isize_void(
                            obj,
                            sel_registerName(c"notificationOccurred:".as_ptr()),
                            kind,
                        );
                        msg_void(obj, sel_release);
                    }
                }
            }
            HapticStyle::Light | HapticStyle::Medium | HapticStyle::Heavy => {
                let cls = objc_getClass(c"UIImpactFeedbackGenerator".as_ptr());
                if !cls.is_null() {
                    let raw = msg0(cls, sel_alloc);
                    if !raw.is_null() {
                        // UIImpactFeedbackStyle: 0 = Light, 1 = Medium, 2 = Heavy
                        let impact = match style {
                            HapticStyle::Light => 0,
                            HapticStyle::Medium => 1,
                            _ => 2,
                        };
                        let obj = msg_isize_ret(
                            raw,
                            sel_registerName(c"initWithStyle:".as_ptr()),
                            impact,
                        );
                        if !obj.is_null() {
                            msg_void(obj, sel_registerName(c"impactOccurred".as_ptr()));
                            msg_void(obj, sel_release);
                        }
                    }
                }
            }
        }
    }
}
