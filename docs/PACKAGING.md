# Astra Desktop Shell, Installers & Hardening Guide

Astra keeps its core renderer native and lean (`wgpu` + custom shaping/BiDi, no WebView), while offering Tauri-inspired desktop-shell primitives in `astra-app`, safe-Rust security helpers, and zero-dependency packaging scripts in `scripts/`.

## Desktop-shell primitives (`crates/astra-app`)

- **Plugins (`AstraPlugin`, `PluginRegistry`)**: `on_init`, short-circuiting `on_window_event`, and reverse-order `on_shutdown` hooks wired via `run_app_with_plugins`.
- **Capabilities (`CapabilityPolicy`, `CapabilitySet`, `Permission`)**: Default-deny per-window ACL where explicit `deny` always overrides `allow`.
- **Multi-window (`WindowManager`, `WindowEntry`)**: Tracks named windows (`"main"`, `"settings"`, etc.) with unique labels, visibility, and focus.
- **Menus & Tray (`MenuItem`, `TrayConfig`)**: Declarative platform-agnostic menu bar and system-tray models with accelerators and recursive `toggle_check`.
- **Custom protocols (`ProtocolRegistry`)**: Case-insensitive URI scheme registry (e.g. `astra://open/settings`).
- **Security (`astra_app::security`)**: Zero-`unsafe` primitives for secret wiping (`SecretBytes`, `SecretString`, `wipe_bytes`), constant-time equality (`ct_eq`), lightweight XOR string masking (`xor_mask`, `deobf_xor_string`), FIPS 180-4 SHA-256 (`sha256`, `sha256_hex`, `verify_sha256_hex`), and runtime anti-debug / preload-injection heuristics (`inspect_runtime_environment`).

## Hardened release profile (`Cargo.toml`)

Use the opt-in `release-hardened` profile for distributable installers:

```bash
cargo build --profile release-hardened -p astra-app --example hello_astra
./scripts/verify_release.sh target/release-hardened/examples/hello_astra
```

Enabled settings: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`, `overflow-checks = true`, and `incremental = false`.

## Packaging & installer scripts (`scripts/`)

| Script | Purpose | Example |
|---|---|---|
| `bundle_deb.sh` | Build (`release-hardened`) and package a Debian/Ubuntu `.deb` + `.sha256` | `./scripts/bundle_deb.sh hello_astra "Hello Astra" 0.1.0` |
| `bundle_linux.sh` | Package release binary into Freedesktop `AppDir` | `./scripts/bundle_linux.sh hello_astra "Hello Astra"` |
| `bundle_macos.sh` | Build `--release` and package a macOS `.app` bundle | `./scripts/bundle_macos.sh hello_astra dev.astra.hello "Hello Astra"` |
| `generate_icons.sh` | Generate `AppIcon.iconset` + `.icns` from one square PNG | `./scripts/generate_icons.sh icon-1024.png` |
| `sign_macos.sh` | Sign (ad-hoc or Developer ID) and strictly verify `.app` | `./scripts/sign_macos.sh "target/bundle/Hello Astra.app" "Developer ID Application: ..." scripts/entitlements.macos.plist` |
| `entitlements.macos.plist` | Minimal-privilege Hardened Runtime entitlements (`get-task-allow=false`) | Passed as arg 3 to `sign_macos.sh` |
| `bundle_dmg.sh` | Wrap `.app` + `/Applications` symlink into compressed `.dmg` | `./scripts/bundle_dmg.sh "target/bundle/Hello Astra.app"` |
| `bundle_windows.ps1` | Package release `.exe` into portable `.zip` (+ optional NSIS installer) | `./scripts/bundle_windows.ps1 -Example hello_astra -DisplayName "Hello Astra"` |
| `verify_release.sh` | Audit binary (symbols, PIE/ASLR, NX stack, RELRO) and emit SHA-256 | `./scripts/verify_release.sh target/release-hardened/examples/hello_astra` |
| `bench_windowed.sh` | Measure release `phys_footprint`/`PSS`/`RSS` + idle `%CPU` | `./scripts/bench_windowed.sh hello_astra 5` |

## Typical release pipelines

**Linux (`.deb`)**

```bash
./scripts/bundle_deb.sh hello_astra "Hello Astra" 0.1.0
./scripts/verify_release.sh target/release-hardened/examples/hello_astra
```

**macOS (signed `.app` + `.dmg`)**

```bash
./scripts/bundle_macos.sh hello_astra dev.astra.hello "Hello Astra"
./scripts/sign_macos.sh "target/bundle/Hello Astra.app" "Developer ID Application: Your Name" scripts/entitlements.macos.plist
./scripts/bundle_dmg.sh "target/bundle/Hello Astra.app"
```

## Reverse-engineering resistance: honest boundaries

- **What this defends against:** casual `strings(1)` extraction (`xor_mask` + `strip = "symbols"`), symbol-assisted disassembly (`lto = "fat"` + `strip = "symbols"`), debugger attach on notarized macOS builds (`get-task-allow = false`), `LD_PRELOAD` / `DYLD_INSERT_LIBRARIES` / `TracerPid` attachment detection, secret leakage in logs or freed heap buffers (`SecretString` + `wipe_bytes`), timing side-channels (`ct_eq`), and silent artifact tampering (`sha256_hex` / `.sha256`).
- **What client-side hardening cannot guarantee:** any determined attacker with root/physical control over the machine can still patch branches or inspect memory at runtime. Never embed master API keys, private signing keys, or authoritative license checks solely inside a desktop binary — keep sensitive enforcement server-side.
