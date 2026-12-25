//! Cross-platform OS dynamic theme snapshots (Material You, accent color, contrast level).

use serde::{Deserialize, Serialize};

/// Exact 21 semantic Material 3 color roles delivered directly by the host OS (e.g. Android 14+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicColorRoles {
    pub primary: [u8; 3],
    pub on_primary: [u8; 3],
    pub primary_container: [u8; 3],
    pub on_primary_container: [u8; 3],
    pub secondary: [u8; 3],
    pub on_secondary: [u8; 3],
    pub secondary_container: [u8; 3],
    pub tertiary: [u8; 3],
    pub on_tertiary: [u8; 3],
    pub surface: [u8; 3],
    pub surface_container_lowest: [u8; 3],
    pub surface_container_low: [u8; 3],
    pub surface_container: [u8; 3],
    pub surface_container_high: [u8; 3],
    pub surface_container_highest: [u8; 3],
    pub on_surface: [u8; 3],
    pub on_surface_variant: [u8; 3],
    pub outline: [u8; 3],
    pub outline_variant: [u8; 3],
    pub error: [u8; 3],
    pub on_error: [u8; 3],
}

/// Level of dynamic color fidelity available from the host operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DynamicColorSource {
    /// Android 14+ (or equivalent): full OS-computed dark and light semantic palettes.
    FullScheme {
        dark: DynamicColorRoles,
        light: DynamicColorRoles,
    },
    /// Android 12–13 / desktop accent color: single seed color for tonal derivation.
    SeedColor([u8; 3]),
    /// Host OS does not expose dynamic colors.
    #[default]
    None,
}

/// Snapshot of the host OS appearance, accessibility contrast, and dynamic color source.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SystemThemeSnapshot {
    pub dark_mode: bool,
    /// Normalized contrast preference (`0.0` = standard, `0.5` = medium, `1.0` = high).
    pub contrast_level: f32,
    pub dynamic_color: DynamicColorSource,
}

impl Default for SystemThemeSnapshot {
    fn default() -> Self {
        Self {
            dark_mode: true,
            contrast_level: 0.0,
            dynamic_color: DynamicColorSource::None,
        }
    }
}

impl SystemThemeSnapshot {
    /// Returns a representative RGB seed color from either `FullScheme` or `SeedColor`.
    #[must_use]
    pub const fn seed_color(&self) -> Option<[u8; 3]> {
        match self.dynamic_color {
            DynamicColorSource::FullScheme { dark, light } => {
                if self.dark_mode {
                    Some(dark.primary)
                } else {
                    Some(light.primary)
                }
            }
            DynamicColorSource::SeedColor(rgb) => Some(rgb),
            DynamicColorSource::None => None,
        }
    }
}

/// Application-level preference controlling where theme colors originate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeSource {
    #[default]
    SystemDynamic,
    Seed([u8; 3]),
    Custom,
}

/// Port for querying live OS theme, contrast, and Material You / accent color state.
pub trait SystemThemePort {
    /// Reads the current host OS dynamic theme snapshot.
    fn read_snapshot(&self) -> SystemThemeSnapshot;
}

/// No-op system theme port for headless tests and unsupported environments.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSystemThemePort;

impl SystemThemePort for NoopSystemThemePort {
    fn read_snapshot(&self) -> SystemThemeSnapshot {
        SystemThemeSnapshot::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_roles(primary: [u8; 3]) -> DynamicColorRoles {
        DynamicColorRoles {
            primary,
            on_primary: [0, 0, 0],
            primary_container: [20, 40, 20],
            on_primary_container: [220, 240, 220],
            secondary: [120, 140, 120],
            on_secondary: [0, 0, 0],
            secondary_container: [30, 40, 30],
            tertiary: [100, 130, 150],
            on_tertiary: [0, 0, 0],
            surface: [16, 18, 16],
            surface_container_lowest: [10, 12, 10],
            surface_container_low: [20, 22, 20],
            surface_container: [24, 26, 24],
            surface_container_high: [30, 32, 30],
            surface_container_highest: [36, 38, 36],
            on_surface: [230, 232, 230],
            on_surface_variant: [190, 194, 190],
            outline: [140, 145, 140],
            outline_variant: [65, 70, 65],
            error: [255, 180, 171],
            on_error: [105, 0, 5],
        }
    }

    #[test]
    fn seed_color_resolves_across_all_dynamic_sources() {
        let none = SystemThemeSnapshot::default();
        assert_eq!(none.seed_color(), None);

        let seed = SystemThemeSnapshot {
            dark_mode: true,
            contrast_level: 0.0,
            dynamic_color: DynamicColorSource::SeedColor([10, 20, 30]),
        };
        assert_eq!(seed.seed_color(), Some([10, 20, 30]));

        let full_dark = SystemThemeSnapshot {
            dark_mode: true,
            contrast_level: 0.5,
            dynamic_color: DynamicColorSource::FullScheme {
                dark: sample_roles([100, 200, 150]),
                light: sample_roles([40, 90, 60]),
            },
        };
        assert_eq!(full_dark.seed_color(), Some([100, 200, 150]));

        let full_light = SystemThemeSnapshot {
            dark_mode: false,
            ..full_dark
        };
        assert_eq!(full_light.seed_color(), Some([40, 90, 60]));
        assert_eq!(ThemeSource::default(), ThemeSource::SystemDynamic);
        assert_eq!(
            NoopSystemThemePort.read_snapshot(),
            SystemThemeSnapshot::default()
        );
    }
}
