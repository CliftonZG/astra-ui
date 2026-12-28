//! Hex color parsing and tint/shade ramp generation for styling existing Astra primitives.

/// Parses `#RGB`, `#RRGGBB`, or `#RRGGBBAA` into normalized RGBA floats (`0.0..=1.0`).
#[must_use]
pub fn parse_hex_rgba(hex: &str) -> Option<[f32; 4]> {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    match s.len() {
        3 => {
            let mut it = s.chars().map(|c| c.to_digit(16));
            let r = it.next()?? as u8;
            let g = it.next()?? as u8;
            let b = it.next()?? as u8;
            Some([
                f32::from(r * 17) / 255.0,
                f32::from(g * 17) / 255.0,
                f32::from(b * 17) / 255.0,
                1.0,
            ])
        }
        6 => Some([
            f32::from(byte(0)?) / 255.0,
            f32::from(byte(2)?) / 255.0,
            f32::from(byte(4)?) / 255.0,
            1.0,
        ]),
        8 => Some([
            f32::from(byte(0)?) / 255.0,
            f32::from(byte(2)?) / 255.0,
            f32::from(byte(4)?) / 255.0,
            f32::from(byte(6)?) / 255.0,
        ]),
        _ => None,
    }
}

/// Mixes `base` toward white (`amount > 0`) or black (`amount < 0`), preserving alpha.
#[must_use]
pub fn adjust_tone(base: [f32; 4], amount: f32) -> [f32; 4] {
    let t = amount.clamp(-1.0, 1.0);
    let target = if t >= 0.0 { 1.0 } else { 0.0 };
    let k = t.abs();
    [
        base[0] + (target - base[0]) * k,
        base[1] + (target - base[1]) * k,
        base[2] + (target - base[2]) * k,
        base[3],
    ]
}

/// Generates a 5-step tonal ramp `[darker, dark, base, light, lighter]`.
#[must_use]
pub fn tonal_ramp(base: [f32; 4]) -> [[f32; 4]; 5] {
    [
        adjust_tone(base, -0.40),
        adjust_tone(base, -0.20),
        base,
        adjust_tone(base, 0.20),
        adjust_tone(base, 0.40),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_generates_tonal_ramp() {
        let c = parse_hex_rgba("#ff8000").unwrap();
        assert!((c[0] - 1.0).abs() < 1e-4);
        assert!((c[1] - 128.0 / 255.0).abs() < 1e-4);
        assert_eq!(c[3], 1.0);
        let ramp = tonal_ramp(c);
        assert!(ramp[0][0] < ramp[2][0]);
        assert!(ramp[4][1] > ramp[2][1]);
    }
}
