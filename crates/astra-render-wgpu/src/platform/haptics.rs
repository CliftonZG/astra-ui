//! Cross-platform native haptic actuator implementation behind [`astra_platform::HapticPort`].
//!
//! Apps call `haptics.trigger(HapticStyle::...)` or `haptics.play(&HapticEffect::...)` once in
//! shared code with zero `#[cfg]` branches.
//! - **macOS**: triggers `NSHapticFeedbackManager.defaultPerformer` (Force Touch trackpad),
//!   gracefully degrading parametric pulses and waveforms to the closest pattern.
//! - **Android**: invokes `VibrationEffect.createOneShot` / `VibrationEffect.createWaveform` via JNI.
//! - **Other targets**: safe no-op until platform bridges are added.

#[cfg(any(target_os = "macos", target_os = "android"))]
use astra_platform::HapticStyle;
use astra_platform::{HapticCapabilities, HapticEffect, HapticPolicy, HapticPort};

/// Native OS haptic feedback adapter selected automatically at compile time.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeHapticPort {
    pub policy: HapticPolicy,
}

impl NativeHapticPort {
    /// Creates a native haptic port with the default [`HapticPolicy`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a native haptic port governed by an explicit [`HapticPolicy`].
    #[must_use]
    pub const fn with_policy(policy: HapticPolicy) -> Self {
        Self { policy }
    }
}

impl HapticPort for NativeHapticPort {
    fn capabilities(&self) -> HapticCapabilities {
        native_capabilities()
    }

    fn play(&self, effect: &HapticEffect) {
        if !self.policy.enabled {
            return;
        }
        play_native(effect, self.policy);
    }
}

#[cfg(target_os = "macos")]
const fn native_capabilities() -> HapticCapabilities {
    HapticCapabilities {
        supports_haptics: true,
        supports_amplitude: false,
        supports_waveform: false,
        supports_sharpness: false,
    }
}

#[cfg(target_os = "android")]
const fn native_capabilities() -> HapticCapabilities {
    HapticCapabilities {
        supports_haptics: true,
        supports_amplitude: true,
        supports_waveform: true,
        supports_sharpness: false,
    }
}

#[cfg(target_os = "ios")]
const fn native_capabilities() -> HapticCapabilities {
    HapticCapabilities {
        supports_haptics: true,
        supports_amplitude: false,
        supports_waveform: false,
        supports_sharpness: false,
    }
}

#[cfg(not(any(target_os = "macos", target_os = "android", target_os = "ios")))]
const fn native_capabilities() -> HapticCapabilities {
    HapticCapabilities {
        supports_haptics: false,
        supports_amplitude: false,
        supports_waveform: false,
        supports_sharpness: false,
    }
}

#[cfg(target_os = "macos")]
fn play_native(effect: &HapticEffect, policy: HapticPolicy) {
    // NSHapticFeedbackPattern: Generic = 0, Alignment = 1, LevelChange = 2
    let pattern: isize = match effect {
        HapticEffect::Semantic(style) => match style {
            HapticStyle::Selection | HapticStyle::Light => 1,
            HapticStyle::Medium | HapticStyle::Success => 0,
            HapticStyle::Heavy | HapticStyle::Warning | HapticStyle::Error => 2,
        },
        HapticEffect::Pulse { intensity, .. } => {
            let eff = policy.effective_intensity(*intensity);
            if eff <= 0.0 {
                return;
            }
            if eff < 0.4 {
                1
            } else if eff < 0.75 {
                0
            } else {
                2
            }
        }
        HapticEffect::Waveform(steps) => {
            let peak = steps
                .iter()
                .map(|s| policy.effective_intensity(s.intensity))
                .fold(0.0_f32, f32::max);
            if peak <= 0.0 {
                return;
            }
            if peak < 0.4 {
                1
            } else if peak < 0.75 {
                0
            } else {
                2
            }
        }
        HapticEffect::Custom { .. } => return,
    };
    perform_macos_haptic(pattern);
}

#[cfg(target_os = "macos")]
fn perform_macos_haptic(pattern: isize) {
    use std::ffi::{c_char, c_void};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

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
fn play_native(effect: &HapticEffect, policy: HapticPolicy) {
    match effect {
        HapticEffect::Semantic(style) => {
            let (ms, raw_amp): (i64, f32) = match style {
                HapticStyle::Selection => (8, 80.0 / 255.0),
                HapticStyle::Light => (12, 100.0 / 255.0),
                HapticStyle::Medium => (18, 150.0 / 255.0),
                HapticStyle::Heavy => (28, 220.0 / 255.0),
                HapticStyle::Success => (15, 140.0 / 255.0),
                HapticStyle::Warning => (22, 180.0 / 255.0),
                HapticStyle::Error => (35, 1.0),
            };
            let amp = (policy.effective_intensity(raw_amp) * 255.0).round() as i32;
            if amp > 0 {
                let _ = trigger_android_oneshot(ms, amp.clamp(1, 255));
            }
        }
        HapticEffect::Pulse {
            duration_ms,
            intensity,
            ..
        } => {
            let amp = (policy.effective_intensity(*intensity) * 255.0).round() as i32;
            if *duration_ms > 0 && amp > 0 {
                let _ = trigger_android_oneshot(i64::from(*duration_ms), amp.clamp(1, 255));
            }
        }
        HapticEffect::Waveform(steps) => {
            if steps.is_empty() {
                return;
            }
            let mut timings = Vec::with_capacity(steps.len() * 2);
            let mut amplitudes = Vec::with_capacity(steps.len() * 2);
            for step in steps {
                if step.delay_ms > 0 {
                    timings.push(i64::from(step.delay_ms));
                    amplitudes.push(0);
                }
                if step.duration_ms > 0 {
                    let amp = (policy.effective_intensity(step.intensity) * 255.0).round() as i32;
                    timings.push(i64::from(step.duration_ms));
                    amplitudes.push(amp.clamp(0, 255));
                }
            }
            if !timings.is_empty() && amplitudes.iter().any(|&a| a > 0) {
                let _ = trigger_android_waveform(&timings, &amplitudes);
            }
        }
        HapticEffect::Custom { .. } => {}
    }
}

#[cfg(target_os = "android")]
fn with_android_vibrator<F>(f: F) -> Result<(), jni::errors::Error>
where
    F: FnOnce(&mut jni::JNIEnv<'_>, &jni::objects::JObject<'_>) -> Result<(), jni::errors::Error>,
{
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
    f(&mut env, &vibrator)
}

#[cfg(target_os = "android")]
fn trigger_android_oneshot(ms: i64, amp: i32) -> Result<(), jni::errors::Error> {
    use jni::objects::JValue;

    with_android_vibrator(|env, vibrator| {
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
            vibrator,
            "vibrate",
            "(Landroid/os/VibrationEffect;)V",
            &[JValue::Object(&effect)],
        );
        Ok(())
    })
}

#[cfg(target_os = "android")]
fn trigger_android_waveform(timings: &[i64], amplitudes: &[i32]) -> Result<(), jni::errors::Error> {
    use jni::objects::JValue;

    with_android_vibrator(|env, vibrator| {
        let j_timings = env.new_long_array(timings.len() as i32)?;
        env.set_long_array_region(&j_timings, 0, timings)?;
        let j_amps = env.new_int_array(amplitudes.len() as i32)?;
        env.set_int_array_region(&j_amps, 0, amplitudes)?;

        let effect_cls = env.find_class("android/os/VibrationEffect")?;
        let effect = env
            .call_static_method(
                effect_cls,
                "createWaveform",
                "([J[II)Landroid/os/VibrationEffect;",
                &[
                    JValue::Object(&j_timings),
                    JValue::Object(&j_amps),
                    JValue::Int(-1),
                ],
            )?
            .l()?;
        let _ = env.call_method(
            vibrator,
            "vibrate",
            "(Landroid/os/VibrationEffect;)V",
            &[JValue::Object(&effect)],
        );
        Ok(())
    })
}

#[cfg(target_os = "ios")]
fn play_native(effect: &HapticEffect, policy: HapticPolicy) {
    crate::platform::ios::haptics::play_ios_haptic(effect, policy);
}

#[cfg(not(any(target_os = "macos", target_os = "android", target_os = "ios")))]
fn play_native(_effect: &HapticEffect, _policy: HapticPolicy) {}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_platform::{HapticStep, HapticStyle};

    #[test]
    fn native_haptic_port_supports_all_tiers_and_policy() {
        let port = NativeHapticPort::new();
        let caps = port.capabilities();
        #[cfg(target_os = "macos")]
        assert!(caps.supports_haptics);
        #[cfg(target_os = "android")]
        assert!(caps.supports_haptics && caps.supports_amplitude && caps.supports_waveform);
        #[cfg(not(any(target_os = "macos", target_os = "android")))]
        assert!(!caps.supports_haptics);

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
        port.play(&HapticEffect::Pulse {
            duration_ms: 15,
            intensity: 0.6,
            sharpness: 0.4,
        });
        port.play(&HapticEffect::Waveform(vec![
            HapticStep {
                delay_ms: 0,
                duration_ms: 10,
                intensity: 0.5,
                sharpness: 0.5,
            },
            HapticStep {
                delay_ms: 20,
                duration_ms: 15,
                intensity: 0.9,
                sharpness: 0.8,
            },
        ]));
        port.play(&HapticEffect::Custom {
            tag: "test".into(),
            payload: vec![1, 2, 3],
        });

        let disabled = NativeHapticPort::with_policy(HapticPolicy {
            enabled: false,
            intensity_scale: 1.0,
        });
        disabled.trigger(HapticStyle::Heavy);
        disabled.play(&HapticEffect::Pulse {
            duration_ms: 20,
            intensity: 1.0,
            sharpness: 1.0,
        });
    }
}
