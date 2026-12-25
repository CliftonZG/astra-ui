//! Pure-Rust Linux 3-tier system theme snapshot parsers and fallback reader.
//!
//! Avoids linking `libgtk`/`libQt` and keeps zero unsafe code:
//! - Tier 1 parsers: XDG Desktop Portal `org.freedesktop.appearance` values
//!   (`color-scheme`, `accent-color`, `contrast`).
//! - Tier 2 reader: KDE Plasma `~/.config/kdeglobals` INI palette hints.
//! - Tier 3 fallback: `GTK_THEME` suffix check for minimal WMs (Hyprland, Sway, i3).

use astra_platform::{DynamicColorSource, SystemThemeSnapshot};

/// Parses XDG portal `org.freedesktop.appearance.color-scheme`:
/// `1` = prefer dark, `2` = prefer light, `0`/other = no preference.
#[must_use]
pub const fn parse_portal_color_scheme(value: u32) -> Option<bool> {
    match value {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Parses XDG portal `org.freedesktop.appearance.accent-color` `(ddd)` in `[0.0, 1.0]`.
/// Out-of-range or non-finite tuples mean "unset" per the portal specification.
#[must_use]
pub fn parse_portal_accent_color(r: f64, g: f64, b: f64) -> Option<[u8; 3]> {
    let in_range = |v: f64| v.is_finite() && (0.0..=1.0).contains(&v);
    if !(in_range(r) && in_range(g) && in_range(b)) {
        return None;
    }
    Some([
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    ])
}

/// Parses XDG portal `org.freedesktop.appearance.contrast` (`0` normal, `1` high).
#[must_use]
pub const fn parse_portal_contrast(value: u32) -> f32 {
    if value == 1 {
        1.0
    } else {
        0.0
    }
}

/// Parses an `R,G,B` triple from a KDE `kdeglobals` INI entry.
fn parse_kde_rgb(raw: &str) -> Option<[u8; 3]> {
    let mut parts = raw.trim().split(',');
    let r = parts.next()?.trim().parse::<u8>().ok()?;
    let g = parts.next()?.trim().parse::<u8>().ok()?;
    let b = parts.next()?.trim().parse::<u8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([r, g, b])
}

/// Extracts `dark_mode` and accent `SeedColor` from a KDE Plasma `kdeglobals` INI file.
#[must_use]
pub fn parse_kdeglobals(content: &str) -> SystemThemeSnapshot {
    let mut section = "";
    let mut window_bg: Option<[u8; 3]> = None;
    let mut selection_bg: Option<[u8; 3]> = None;
    let mut color_scheme_name: Option<&str> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name.trim();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match (section, key) {
            ("Colors:Window", "BackgroundNormal") => window_bg = parse_kde_rgb(val),
            ("Colors:Selection", "BackgroundNormal") => selection_bg = parse_kde_rgb(val),
            ("General", "ColorScheme") => color_scheme_name = Some(val),
            _ => {}
        }
    }

    let dark_mode = if let Some([r, g, b]) = window_bg {
        // Perceived luminance threshold (Rec. 709) to classify dark vs light surface.
        let lum = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
        lum < 128.0
    } else if let Some(name) = color_scheme_name {
        let lower = name.to_ascii_lowercase();
        lower.contains("dark") || lower.contains("night") || !lower.contains("light")
    } else {
        true
    };

    SystemThemeSnapshot {
        dark_mode,
        contrast_level: 0.0,
        dynamic_color: selection_bg.map_or(DynamicColorSource::None, DynamicColorSource::SeedColor),
    }
}

/// Fallback dark/light detection from `GTK_THEME` for minimal WMs (Hyprland, Sway, i3).
#[must_use]
pub fn parse_gtk_theme_dark(gtk_theme: &str) -> Option<bool> {
    let lower = gtk_theme.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.ends_with(":dark") || lower.ends_with("-dark") {
        Some(true)
    } else if lower.ends_with(":light") || lower.ends_with("-light") {
        Some(false)
    } else {
        None
    }
}

/// Reads the best-effort Linux theme snapshot without linking GTK/Qt.
#[cfg(target_os = "linux")]
#[must_use]
pub fn read_linux_snapshot() -> SystemThemeSnapshot {
    if let Some(config_dir) = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
    {
        if let Ok(content) = std::fs::read_to_string(config_dir.join("kdeglobals")) {
            return parse_kdeglobals(&content);
        }
    }
    if let Ok(gtk_theme) = std::env::var("GTK_THEME") {
        if let Some(dark) = parse_gtk_theme_dark(&gtk_theme) {
            return SystemThemeSnapshot {
                dark_mode: dark,
                contrast_level: 0.0,
                dynamic_color: DynamicColorSource::None,
            };
        }
    }
    SystemThemeSnapshot::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_parsers_handle_spec_values_and_out_of_range() {
        assert_eq!(parse_portal_color_scheme(0), None);
        assert_eq!(parse_portal_color_scheme(1), Some(true));
        assert_eq!(parse_portal_color_scheme(2), Some(false));
        assert_eq!(
            parse_portal_accent_color(0.2, 0.5, 1.0),
            Some([51, 128, 255])
        );
        assert_eq!(parse_portal_accent_color(-0.1, 0.5, 0.5), None);
        assert_eq!(parse_portal_accent_color(f64::NAN, 0.5, 0.5), None);
        assert_eq!(parse_portal_contrast(0), 0.0);
        assert_eq!(parse_portal_contrast(1), 1.0);
    }

    #[test]
    fn kdeglobals_parser_extracts_dark_light_and_accent() {
        let dark_ini = "\
[General]
ColorScheme=BreezeDark

[Colors:Window]
BackgroundNormal=42,46,50

[Colors:Selection]
BackgroundNormal=61,174,233
";
        let dark = parse_kdeglobals(dark_ini);
        assert!(dark.dark_mode);
        assert_eq!(
            dark.dynamic_color,
            DynamicColorSource::SeedColor([61, 174, 233])
        );

        let light_ini = "\
[Colors:Window]
BackgroundNormal=239,240,241

[Colors:Selection]
BackgroundNormal=29,153,243
";
        let light = parse_kdeglobals(light_ini);
        assert!(!light.dark_mode);
        assert_eq!(
            light.dynamic_color,
            DynamicColorSource::SeedColor([29, 153, 243])
        );
    }

    #[test]
    fn gtk_theme_suffix_fallback_works_for_minimal_wms() {
        assert_eq!(parse_gtk_theme_dark("Adwaita:dark"), Some(true));
        assert_eq!(parse_gtk_theme_dark("Breeze-Dark"), Some(true));
        assert_eq!(parse_gtk_theme_dark("Adwaita:light"), Some(false));
        assert_eq!(parse_gtk_theme_dark("Adwaita"), None);
        assert_eq!(parse_gtk_theme_dark(""), None);
    }
}
