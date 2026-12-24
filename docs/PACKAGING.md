# Astra Desktop Shell & Packaging Guide

Astra keeps its core renderer native and lean (`wgpu` + custom shaping/BiDi, no WebView), while offering Tauri-inspired desktop-shell primitives in `astra-app` and zero-dependency packaging scripts in `scripts/`.

## Desktop-shell primitives (`crates/astra-app`)

- **Plugins (`AstraPlugin`, `PluginRegistry`)**: `on_init`, short-circuiting `on_window_event`, and reverse-order `on_shutdown` hooks wired via `run_app_with_plugins`.
- **Capabilities (`CapabilityPolicy`, `CapabilitySet`, `Permission`)**: Default-deny per-window ACL where explicit `deny` always overrides `allow`.
- **Multi-window (`WindowManager`, `WindowEntry`)**: Tracks named windows (`"main"`, `"settings"`, etc.) with unique labels, visibility, and focus.
- **Menus & Tray (`MenuItem`, `TrayConfig`)**: Declarative platform-agnostic menu bar and system-tray models with accelerators and recursive `toggle_check`.
- **Custom protocols (`ProtocolRegistry`)**: Case-insensitive URI scheme registry (e.g. `astra://open/settings`).

## Packaging & distribution scripts (`scripts/`)

| Script | Purpose | Example |
|---|---|---|
| `bundle_macos.sh` | Build `--release` and package a macOS `.app` bundle | `./scripts/bundle_macos.sh hello_astra dev.astra.hello "Hello Astra"` |
| `generate_icons.sh` | Generate `AppIcon.iconset` + `.icns` from one square PNG | `./scripts/generate_icons.sh icon-1024.png` |
| `sign_macos.sh` | Sign (ad-hoc or Developer ID) and strictly verify `.app` | `./scripts/sign_macos.sh "target/bundle/Hello Astra.app"` |
| `bundle_dmg.sh` | Wrap `.app` + `/Applications` symlink into compressed `.dmg` | `./scripts/bundle_dmg.sh "target/bundle/Hello Astra.app"` |
| `bundle_linux.sh` | Package release binary into Freedesktop `AppDir` | `./scripts/bundle_linux.sh hello_astra "Hello Astra"` |
| `bundle_windows.ps1` | Package release `.exe` into portable `.zip` (+ optional NSIS installer) | `./scripts/bundle_windows.ps1 -Example hello_astra -DisplayName "Hello Astra"` |
| `bench_windowed.sh` | Measure release `phys_footprint`/`PSS`/`RSS` + idle `%CPU` | `./scripts/bench_windowed.sh hello_astra 5` |

## Typical macOS release pipeline

```bash
./scripts/bundle_macos.sh hello_astra dev.astra.hello "Hello Astra"
./scripts/sign_macos.sh "target/bundle/Hello Astra.app"
./scripts/bundle_dmg.sh "target/bundle/Hello Astra.app"
```
