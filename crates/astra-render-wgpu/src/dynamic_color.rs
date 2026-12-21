//! Native OS wallpaper / Dynamic Color seed extraction (Android 12+ Monet palette).

/// Reads the system accent seed color as `[r, g, b]` when supported by the host OS.
///
/// - **Android 12+**: queries `android.R.color.system_accent1_500` (`0x0106003a`) via JNI.
/// - **Other targets**: returns `None` so apps cleanly fall back to their brand seed color.
#[must_use]
pub fn read_system_seed_color() -> Option<[u8; 3]> {
    read_platform_seed()
}

#[cfg(target_os = "android")]
fn read_platform_seed() -> Option<[u8; 3]> {
    use jni::objects::{JObject, JValue};

    // android.R.color.system_accent1_500 (introduced in API 31 / Android 12)
    const SYSTEM_ACCENT1_500: i32 = 0x0106_003a;

    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };

    let resources = env
        .call_method(&activity, "getResources", "()Landroid/content/res/Resources;", &[])
        .ok()?
        .l()
        .ok()?;
    if resources.is_null() {
        return None;
    }

    let argb = env
        .call_method(
            &resources,
            "getColor",
            "(ILandroid/content/res/Resources$Theme;)I",
            &[JValue::Int(SYSTEM_ACCENT1_500), JValue::Object(&JObject::null())],
        )
        .ok()?
        .i()
        .ok()?;
    let r = ((argb >> 16) & 0xFF) as u8;
    let g = ((argb >> 8) & 0xFF) as u8;
    let b = (argb & 0xFF) as u8;
    Some([r, g, b])
}

#[cfg(not(target_os = "android"))]
const fn read_platform_seed() -> Option<[u8; 3]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_system_seed_color_does_not_panic() {
        let _ = read_system_seed_color();
    }
}
