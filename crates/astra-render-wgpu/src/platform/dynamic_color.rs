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
        .call_method(
            &activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )
        .ok()?
        .l()
        .ok()?;
    if resources.is_null() {
        return None;
    }

    // Read OS dark mode from Configuration.uiMode (UI_MODE_NIGHT_MASK = 0x30, NIGHT_YES = 0x20).
    let dark_mode = env
        .call_method(
            &resources,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )
        .ok()
        .and_then(|v| v.l().ok())
        .and_then(|cfg| {
            if cfg.is_null() {
                None
            } else {
                env.get_field(&cfg, "uiMode", "I")
                    .ok()
                    .and_then(|f| f.i().ok())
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
        17170571, 17170572, 17170569, 17170570, 17170575, 17170576, 17170573, 17170579, 17170580,
        17170583, 17170586, 17170585, 17170587, 17170588, 17170589, 17170584, 17170593, 17170594,
        17170625, 17170595, 17170596,
    ];
    const LIGHT_IDS: [i32; 21] = [
        17170528, 17170529, 17170526, 17170527, 17170532, 17170533, 17170530, 17170536, 17170537,
        17170540, 17170543, 17170542, 17170544, 17170545, 17170546, 17170541, 17170550, 17170551,
        17170624, 17170552, 17170553,
    ];

    let dynamic_color = if let (Some(dark), Some(light)) = (
        read_roles(&mut env, &DARK_IDS),
        read_roles(&mut env, &LIGHT_IDS),
    ) {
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

#[cfg(target_os = "macos")]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    use astra_platform::DynamicColorSource;
    use std::ffi::{c_char, c_void, CStr};

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let mut dark_mode = true;
    let mut dynamic_color = DynamicColorSource::None;

    unsafe {
        let msg0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg1: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const c_void);
        let msg_rgba: extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut f64,
            *mut f64,
            *mut f64,
            *mut f64,
        ) = std::mem::transmute(objc_msgSend as *const c_void);
        let msg_utf8: extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
            std::mem::transmute(objc_msgSend as *const c_void);

        // Read macOS live accent color in sRGB via NSColor.controlAccentColor.
        let ns_color = objc_getClass(c"NSColor".as_ptr());
        let ns_color_space = objc_getClass(c"NSColorSpace".as_ptr());
        if !ns_color.is_null() && !ns_color_space.is_null() {
            let accent = msg0(ns_color, sel_registerName(c"controlAccentColor".as_ptr()));
            let srgb = msg0(ns_color_space, sel_registerName(c"sRGBColorSpace".as_ptr()));
            if !accent.is_null() && !srgb.is_null() {
                let converted = msg1(
                    accent,
                    sel_registerName(c"colorUsingColorSpace:".as_ptr()),
                    srgb,
                );
                if !converted.is_null() {
                    let (mut r, mut g, mut b, mut a) = (0.0_f64, 0.0_f64, 0.0_f64, 1.0_f64);
                    msg_rgba(
                        converted,
                        sel_registerName(c"getRed:green:blue:alpha:".as_ptr()),
                        &mut r,
                        &mut g,
                        &mut b,
                        &mut a,
                    );
                    dynamic_color = DynamicColorSource::SeedColor([
                        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
                    ]);
                }
            }
        }

        // Read live appearance only if NSApp is initialized.
        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        if !ns_app_cls.is_null() {
            let app = msg0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
            if !app.is_null() {
                let appearance = msg0(app, sel_registerName(c"effectiveAppearance".as_ptr()));
                if !appearance.is_null() {
                    let name = msg0(appearance, sel_registerName(c"name".as_ptr()));
                    if !name.is_null() {
                        let ptr = msg_utf8(name, sel_registerName(c"UTF8String".as_ptr()));
                        if !ptr.is_null() {
                            if let Ok(s) = CStr::from_ptr(ptr).to_str() {
                                dark_mode = s.contains("Dark");
                            }
                        }
                    }
                }
            }
        }
    }

    SystemThemeSnapshot {
        dark_mode,
        contrast_level: 0.0,
        dynamic_color,
    }
}

#[cfg(target_os = "linux")]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    crate::linux_theme::read_linux_snapshot()
}

#[cfg(target_os = "ios")]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    crate::platform::ios::theme::read_ios_snapshot()
}

#[cfg(not(any(
    target_os = "android",
    target_os = "macos",
    target_os = "linux",
    target_os = "ios"
)))]
fn read_platform_snapshot() -> SystemThemeSnapshot {
    SystemThemeSnapshot::default()
}

/// Registers an event-driven OS observer that invokes `on_change` whenever the system accent
/// color or appearance changes (zero polling, 0% idle CPU).
///
/// - **macOS**: subscribes to `AppleColorPreferencesChangedNotification` and
///   `AppleInterfaceThemeChangedNotification` on `CFNotificationCenterGetDistributedCenter()`.
/// - **Other targets**: safe no-op.
pub fn install_system_theme_observer(on_change: impl Fn() + Send + Sync + 'static) {
    install_observer_inner(Box::new(on_change));
}

#[cfg(target_os = "macos")]
fn install_observer_inner(on_change: Box<dyn Fn() + Send + Sync + 'static>) {
    use std::ffi::{c_char, c_void};
    use std::sync::OnceLock;

    static CALLBACK: OnceLock<Box<dyn Fn() + Send + Sync + 'static>> = OnceLock::new();
    static OBSERVER_TAG: u8 = 0;
    let _ = CALLBACK.set(on_change);

    type CFNotificationCallback = extern "C" fn(
        center: *mut c_void,
        observer: *mut c_void,
        name: *const c_void,
        object: *const c_void,
        user_info: *const c_void,
    );

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFNotificationCenterGetLocalCenter() -> *mut c_void;
        fn CFNotificationCenterGetDistributedCenter() -> *mut c_void;
        fn CFNotificationCenterAddObserver(
            center: *mut c_void,
            observer: *const c_void,
            callback: CFNotificationCallback,
            name: *const c_void,
            object: *const c_void,
            suspension_behavior: isize,
        );
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    extern "C" fn handle_notification(
        _center: *mut c_void,
        _observer: *mut c_void,
        _name: *const c_void,
        _object: *const c_void,
        _user_info: *const c_void,
    ) {
        if let Some(cb) = CALLBACK.get() {
            cb();
        }
    }

    // kCFStringEncodingUTF8 = 0x08000100, CFNotificationSuspensionBehaviorDeliverImmediately = 4
    const UTF8: u32 = 0x0800_0100;
    const DELIVER_IMMEDIATELY: isize = 4;

    unsafe {
        let observer_ptr = std::ptr::addr_of!(OBSERVER_TAG).cast::<c_void>();
        // Local center posts NSSystemColorsDidChangeNotification AFTER AppKit refreshes controlAccentColor.
        let local = CFNotificationCenterGetLocalCenter();
        if !local.is_null() {
            let cf_name = CFStringCreateWithCString(
                std::ptr::null(),
                c"NSSystemColorsDidChangeNotification".as_ptr(),
                UTF8,
            );
            if !cf_name.is_null() {
                CFNotificationCenterAddObserver(
                    local,
                    observer_ptr,
                    handle_notification,
                    cf_name,
                    std::ptr::null(),
                    DELIVER_IMMEDIATELY,
                );
                CFRelease(cf_name);
            }
        }
        let distributed = CFNotificationCenterGetDistributedCenter();
        if !distributed.is_null() {
            let cf_name = CFStringCreateWithCString(
                std::ptr::null(),
                c"AppleInterfaceThemeChangedNotification".as_ptr(),
                UTF8,
            );
            if !cf_name.is_null() {
                CFNotificationCenterAddObserver(
                    distributed,
                    observer_ptr,
                    handle_notification,
                    cf_name,
                    std::ptr::null(),
                    DELIVER_IMMEDIATELY,
                );
                CFRelease(cf_name);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn install_observer_inner(_on_change: Box<dyn Fn() + Send + Sync + 'static>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_system_theme_port_does_not_panic() {
        let snap = NativeSystemThemePort.read_snapshot();
        assert!((0.0..=1.0).contains(&snap.contrast_level));
        let _ = read_system_seed_color();
        install_system_theme_observer(|| {});
    }
}
