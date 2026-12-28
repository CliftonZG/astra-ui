use super::sanitize_f32;

/// Continuous OpenType variable font axes (`wght`, `slnt`, `wdth`).
#[derive(Debug, Clone, Copy, PartialEq)]
/// OpenType variable font axis settings (`wght`, `slnt`, `wdth`).
pub struct FontVariation {
    /// Weight axis (`1.0..=1000.0`, default `400.0`).
    pub wght: f32,
    /// Slant axis in degrees (`-90.0..=90.0`, default `0.0`).
    pub slnt: f32,
    /// Width axis percentage (`25.0..=200.0`, default `100.0`).
    pub wdth: f32,
}

impl Default for FontVariation {
    fn default() -> Self {
        Self {
            wght: 400.0,
            slnt: 0.0,
            wdth: 100.0,
        }
    }
}

impl FontVariation {
    /// Creates a new variable font axis tuple.
    #[must_use]
    pub const fn new(wght: f32, slnt: f32, wdth: f32) -> Self {
        Self { wght, slnt, wdth }
    }

    /// Returns a copy with all axes sanitized and clamped to standard OpenType ranges.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            wght: sanitize_f32(self.wght, 400.0).clamp(1.0, 1000.0),
            slnt: sanitize_f32(self.slnt, 0.0).clamp(-90.0, 90.0),
            wdth: sanitize_f32(self.wdth, 100.0).clamp(25.0, 200.0),
        }
    }

    /// Editorial display weight preset for Inter Display.
    #[must_use]
    pub const fn inter_display() -> Self {
        Self {
            wght: 650.0,
            slnt: 0.0,
            wdth: 100.0,
        }
    }

    /// Expressive wide heavy hero preset for Roboto Flex.
    #[must_use]
    pub const fn roboto_flex_hero() -> Self {
        Self {
            wght: 800.0,
            slnt: -4.0,
            wdth: 112.0,
        }
    }
}

/// Descriptor for a custom or variable font face loaded into an Astra application.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomFontSpec {
    pub family: String,
    pub bytes_len: usize,
    pub variation: FontVariation,
}

impl CustomFontSpec {
    /// Creates a custom font descriptor with clamped variation axes.
    #[must_use]
    pub fn new(family: impl Into<String>, bytes_len: usize, variation: FontVariation) -> Self {
        Self {
            family: family.into(),
            bytes_len,
            variation: variation.clamped(),
        }
    }

    /// Preset descriptor for Inter Display editorial headlines.
    #[must_use]
    pub fn inter_display() -> Self {
        Self {
            family: "Inter Display".to_string(),
            bytes_len: 0,
            variation: FontVariation::inter_display(),
        }
    }

    /// Preset descriptor for Roboto Flex kinetic hero typography.
    #[must_use]
    pub fn roboto_flex_hero() -> Self {
        Self {
            family: "Roboto Flex".to_string(),
            bytes_len: 0,
            variation: FontVariation::roboto_flex_hero(),
        }
    }

    /// Attaches the byte length of the backing font buffer.
    #[must_use]
    pub const fn with_bytes_len(mut self, bytes_len: usize) -> Self {
        self.bytes_len = bytes_len;
        self
    }

    /// Overrides the variable font axes (sanitized & clamped).
    #[must_use]
    pub fn with_variation(mut self, variation: FontVariation) -> Self {
        self.variation = variation.clamped();
        self
    }
}

