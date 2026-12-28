//! Shared AOT `.metallib` shader-library loader with graceful runtime MSL fallback.

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod native {
    use metal::{CompileOptions, Device, Library};

    #[cfg(has_aot_metallib)]
    const AOT_METALLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/astra_shaders.metallib"));

    /// Loads the precompiled AOT `.metallib` library when available (zero runtime
    /// `MTLCompilerService` cost), otherwise compiles `fallback_msl` on demand.
    pub fn load_shader_library(
        device: &Device,
        fallback_msl: &str,
        label: &str,
    ) -> Result<Library, String> {
        #[cfg(has_aot_metallib)]
        {
            if let Ok(lib) = device.new_library_with_data(AOT_METALLIB) {
                return Ok(lib);
            }
        }
        let opts = CompileOptions::new();
        device
            .new_library_with_source(fallback_msl, &opts)
            .map_err(|e| format!("MSL {label} compile failed: {e}"))
    }

    /// Returns `true` if this crate was built with an AOT-compiled `.metallib`.
    #[must_use]
    pub const fn is_aot_compiled() -> bool {
        cfg!(has_aot_metallib)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn aot_metallib_loads_all_expected_entry_points() {
            assert!(
                is_aot_compiled(),
                "expected build.rs to AOT-compile astra_shaders.metallib on Apple targets with Metal Toolchain"
            );
            let Some(device) = Device::system_default() else {
                return;
            };
            let lib = load_shader_library(&device, "", "aot-test")
                .expect("AOT metallib should load with empty fallback MSL");
            for name in [
                "vs_quad",
                "fs_quad",
                "vs_grad",
                "fs_grad",
                "vs_text",
                "fs_text",
                "vs_ripple",
                "fs_ripple",
                "vs_image",
                "fs_image",
                "vs_kawase",
                "fs_down",
                "fs_up",
                "fs_blit",
                "vs_glass",
                "fs_glass",
                "vs_video",
                "fs_video_nv12",
                "fs_video_i420",
                "fs_video_rgba",
            ] {
                assert!(
                    lib.get_function(name, None).is_ok(),
                    "missing shader entry point `{name}` in AOT metallib"
                );
            }
        }
    }
}
