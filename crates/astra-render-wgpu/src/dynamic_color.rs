//! Native OS dynamic theme extraction (Android 14–16 full Material You semantic roles,
//! Android 12–13 Monet seed color, OS dark/light mode, and user contrast level).

use astra_platform::{SystemThemePort, SystemThemeSnapshot};

/// Native OS [`SystemThemePort`] selected automatically at compile time.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeSystemThemePort;

impl SystemThemePort for NativeSystemThemePort {
    fn read_snapshot(&self) -> SystemThemeSnapshot {
        read_platform_snapshot()
    }
}

/// Convenience helper returning the representative OS accent seed color as `[r, g, b]`.
#[must_use]
pub fn read_system_seed_color() -> Option<[u8; 3]> {
    NativeSystemThemePort.read_snapshot().seed_color()
}

#[cfg(target_os = "android")]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    read_android_snapshot().unwrap_or_default()
}

#[cfg(target_os = "android")]
fn read_android_snapshot() -> Option<SystemThemeSnapshot> {
    use astra_platform::{DynamicColorRoles, DynamicColorSource};
    use jni::objects::{JObject, JValue};

    // Verified against android-36/android.jar `android.R$color`.
    const SYSTEM_ACCENT1_500: i32 = 17170494;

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

    // Read OS dark mode from Configuration.uiMode (UI_MODE_NIGHT_MASK = 0x30, NIGHT_YES = 0x20).
    let dark_mode = env
        .call_method(&resources, "getConfiguration", "()Landroid/content/res/Configuration;", &[])
        .ok()
        .and_then(|v| v.l().ok())
        .and_then(|cfg| {
            if cfg.is_null() {
                None
            } else {
                env.get_field(&cfg, "uiMode", "I").ok().and_then(|f| f.i().ok())
            }
        })
        .map_or(true, |mode| (mode & 0x30) == 0x20);
    let _ = env.exception_clear();

    // Read user contrast preference (API 34+ UiModeManager.getContrast()); default 0.0 on older OSes.
    let contrast_level = (|| {
        let svc = env.new_string("uimode").ok()?;
        let mgr = env
            .call_method(
                &activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&svc)],
            )
            .ok()?
            .l()
            .ok()?;
        if mgr.is_null() {
            return None;
        }
        env.call_method(&mgr, "getContrast", "()F", &[])
            .ok()
            .and_then(|v| v.f().ok())
            .map(|c| c.clamp(0.0, 1.0))
    })()
    .unwrap_or(0.0);
    let _ = env.exception_clear();

    let read_rgb = |env: &mut jni::JNIEnv<'_>, res_id: i32| -> Option<[u8; 3]> {
        let res = env.call_method(
            &resources,
            "getColor",
            "(ILandroid/content/res/Resources$Theme;)I",
            &[JValue::Int(res_id), JValue::Object(&JObject::null())],
        );
        match res.and_then(|v| v.i()) {
            Ok(argb) => Some([
                ((argb >> 16) & 0xFF) as u8,
                ((argb >> 8) & 0xFF) as u8,
                (argb & 0xFF) as u8,
            ]),
            Err(_) => {
                let _ = env.exception_clear();
                None
            }
        }
    };

    let read_roles = |env: &mut jni::JNIEnv<'_>, ids: &[i32; 21]| -> Option<DynamicColorRoles> {
        Some(DynamicColorRoles {
            primary: read_rgb(env, ids[0])?,
            on_primary: read_rgb(env, ids[1])?,
            primary_container: read_rgb(env, ids[2])?,
            on_primary_container: read_rgb(env, ids[3])?,
            secondary: read_rgb(env, ids[4])?,
            on_secondary: read_rgb(env, ids[5])?,
            secondary_container: read_rgb(env, ids[6])?,
            tertiary: read_rgb(env, ids[7])?,
            on_tertiary: read_rgb(env, ids[8])?,
            surface: read_rgb(env, ids[9])?,
            surface_container_lowest: read_rgb(env, ids[10])?,
            surface_container_low: read_rgb(env, ids[11])?,
            surface_container: read_rgb(env, ids[12])?,
            surface_container_high: read_rgb(env, ids[13])?,
            surface_container_highest: read_rgb(env, ids[14])?,
            on_surface: read_rgb(env, ids[15])?,
            on_surface_variant: read_rgb(env, ids[16])?,
            outline: read_rgb(env, ids[17])?,
            outline_variant: read_rgb(env, ids[18])?,
            error: read_rgb(env, ids[19])?,
            on_error: read_rgb(env, ids[20])?,
        })
    };

    const DARK_IDS: [i32; 21] = [
        17170571, 17170572, 17170569, 17170570, 17170575, 17170576, 17170573,
        17170579, 17170580, 17170583, 17170586, 17170585, 17170587, 17170588,
        17170589, 17170584, 17170593, 17170594, 17170625, 17170595, 17170596,
    ];
    const LIGHT_IDS: [i32; 21] = [
        17170528, 17170529, 17170526, 17170527, 17170532, 17170533, 17170530,
        17170536, 17170537, 17170540, 17170543, 17170542, 17170544, 17170545,
        17170546, 17170541, 17170550, 17170551, 17170624, 17170552, 17170553,
    ];

    let dynamic_color = if let (Some(dark), Some(light)) =
        (read_roles(&mut env, &DARK_IDS), read_roles(&mut env, &LIGHT_IDS))
    {
        DynamicColorSource::FullScheme { dark, light }
    } else if let Some(seed) = read_rgb(&mut env, SYSTEM_ACCENT1_500) {
        DynamicColorSource::SeedColor(seed)
    } else {
        DynamicColorSource::None
    };

    Some(SystemThemeSnapshot {
        dark_mode,
        contrast_level,
        dynamic_color,
    })
}

#[cfg(not(target_os = "android"))]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    SystemThemeSnapshot::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_system_theme_port_does_not_panic() {
        let snap = NativeSystemThemePort.read_snapshot();
        assert!((0.0..=1.0).contains(&snap.contrast_level));
        let _ = read_system_seed_color();
    }
}
