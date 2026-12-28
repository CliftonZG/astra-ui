//! AOT-compiles all MSL shaders under `src/shaders/*.metal` into a single bundled
//! `$OUT_DIR/astra_shaders.metallib` on Apple targets so runtime startup never invokes
//! the Metal shader compiler (`MTLCompilerService`). Falls back gracefully if `xcrun metal`
//! or `xcrun metallib` is unavailable.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const SHADERS: &[&str] = &[
    "quad.metal",
    "gradient.metal",
    "text.metal",
    "ripple.metal",
    "rounded_image.metal",
    "kawase.metal",
    "glass.metal",
    "video_yuv.metal",
];

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_aot_metallib)");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" && target_os != "ios" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let shader_dir = manifest_dir.join("src").join("shaders");
    for name in SHADERS {
        println!(
            "cargo:rerun-if-changed={}",
            shader_dir.join(name).display()
        );
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let sdk = if target_os == "ios" {
        "iphoneos"
    } else {
        "macosx"
    };

    if !has_tool(sdk, "metal") || !has_tool(sdk, "metallib") {
        println!(
            "cargo:warning=xcrun metal/metallib unavailable for {sdk}; falling back to runtime MSL compilation"
        );
        return;
    }

    let mut airs = Vec::with_capacity(SHADERS.len());
    for name in SHADERS {
        let src = shader_dir.join(name);
        let air = out_dir.join(format!("{name}.air"));
        let status = Command::new("xcrun")
            .args(["-sdk", sdk, "metal", "-O2", "-c"])
            .arg(&src)
            .arg("-o")
            .arg(&air)
            .status();
        match status {
            Ok(s) if s.success() => airs.push(air),
            Ok(s) => {
                println!(
                    "cargo:warning=xcrun metal failed for {name} (exit {s}); falling back to runtime MSL compilation"
                );
                return;
            }
            Err(err) => {
                println!(
                    "cargo:warning=failed to run xcrun metal ({err}); falling back to runtime MSL compilation"
                );
                return;
            }
        }
    }

    let metallib = out_dir.join("astra_shaders.metallib");
    let mut cmd = Command::new("xcrun");
    cmd.args(["-sdk", sdk, "metallib"]);
    for air in &airs {
        cmd.arg(air);
    }
    cmd.arg("-o").arg(&metallib);

    match cmd.status() {
        Ok(s) if s.success() && Path::new(&metallib).is_file() => {
            println!("cargo:rustc-cfg=has_aot_metallib");
        }
        Ok(s) => {
            println!(
                "cargo:warning=xcrun metallib failed (exit {s}); falling back to runtime MSL compilation"
            );
        }
        Err(err) => {
            println!(
                "cargo:warning=failed to run xcrun metallib ({err}); falling back to runtime MSL compilation"
            );
        }
    }
}

fn has_tool(sdk: &str, tool: &str) -> bool {
    Command::new("xcrun")
        .args(["-sdk", sdk, "-f", tool])
        .output()
        .is_ok_and(|o| o.status.success())
}
