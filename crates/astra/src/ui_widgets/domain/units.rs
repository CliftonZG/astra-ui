//! Physical unit conversions for science, engineering, aviation, and geography UIs.

/// Temperature unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
    Kelvin,
}

/// Converts temperatures across Celsius, Fahrenheit, and Kelvin.
#[must_use]
pub fn convert_temp(value: f64, from: TempUnit, to: TempUnit) -> f64 {
    let c = match from {
        TempUnit::Celsius => value,
        TempUnit::Fahrenheit => (value - 32.0) * 5.0 / 9.0,
        TempUnit::Kelvin => value - 273.15,
    };
    match to {
        TempUnit::Celsius => c,
        TempUnit::Fahrenheit => c * 9.0 / 5.0 + 32.0,
        TempUnit::Kelvin => c + 273.15,
    }
}

/// Length unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthUnit {
    Millimeter,
    Meter,
    Kilometer,
    Inch,
    Foot,
    Mile,
    NauticalMile,
}

impl LengthUnit {
    const fn to_meters_factor(self) -> f64 {
        match self {
            Self::Millimeter => 0.001,
            Self::Meter => 1.0,
            Self::Kilometer => 1_000.0,
            Self::Inch => 0.0254,
            Self::Foot => 0.3048,
            Self::Mile => 1_609.344,
            Self::NauticalMile => 1_852.0,
        }
    }
}

/// Converts lengths across metric, imperial, and nautical units.
#[must_use]
pub fn convert_length(value: f64, from: LengthUnit, to: LengthUnit) -> f64 {
    value * from.to_meters_factor() / to.to_meters_factor()
}

/// Formats a byte count into human-readable binary/SI strings (`"1.50 MiB"`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.2} {}", UNITS[idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_temp_length_and_bytes() {
        assert!((convert_temp(100.0, TempUnit::Celsius, TempUnit::Fahrenheit) - 212.0).abs() < 1e-9);
        assert!((convert_temp(0.0, TempUnit::Celsius, TempUnit::Kelvin) - 273.15).abs() < 1e-9);
        assert!((convert_length(1.0, LengthUnit::Mile, LengthUnit::Kilometer) - 1.609344).abs() < 1e-6);
        assert_eq!(format_bytes(1536), "1.50 KiB");
    }
}
