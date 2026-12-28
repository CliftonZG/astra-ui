//! Chemistry formula molar-mass and dilution helpers for lab notebooks and science GUIs.

/// Standard atomic weights (g/mol) for common laboratory elements.
#[must_use]
pub fn atomic_weight(symbol: &str) -> Option<f64> {
    match symbol {
        "H" => Some(1.008),
        "C" => Some(12.011),
        "N" => Some(14.007),
        "O" => Some(15.999),
        "Na" => Some(22.990),
        "Mg" => Some(24.305),
        "P" => Some(30.974),
        "S" => Some(32.06),
        "Cl" => Some(35.45),
        "K" => Some(39.098),
        "Ca" => Some(40.078),
        "Fe" => Some(55.845),
        "Cu" => Some(63.546),
        "Zn" => Some(65.38),
        _ => None,
    }
}

/// Computes molar mass (g/mol) for a flat chemical formula like `"H2O"`, `"NaCl"`, `"C6H12O6"`.
#[must_use]
pub fn molar_mass(formula: &str) -> Option<f64> {
    let bytes = formula.as_bytes();
    let mut i = 0usize;
    let mut total = 0.0f64;
    while i < bytes.len() {
        if !bytes[i].is_ascii_uppercase() {
            return None;
        }
        let start = i;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_lowercase() {
            i += 1;
        }
        let sym = std::str::from_utf8(&bytes[start..i]).ok()?;
        let weight = atomic_weight(sym)?;
        let num_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let count = if num_start == i {
            1.0
        } else {
            std::str::from_utf8(&bytes[num_start..i])
                .ok()?
                .parse::<f64>()
                .ok()?
        };
        total += weight * count;
    }
    (total > 0.0).then_some(total)
}

/// Solves `C1 * V1 = C2 * V2` for the stock volume `V1` required to prepare `(c2, v2)`.
#[must_use]
pub fn dilution_stock_volume(c1: f64, c2: f64, v2: f64) -> Option<f64> {
    (c1 > 0.0 && c2 >= 0.0 && v2 >= 0.0).then_some(c2 * v2 / c1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_molar_mass_and_dilution() {
        let h2o = molar_mass("H2O").unwrap();
        assert!((h2o - 18.015).abs() < 0.01);
        let nacl = molar_mass("NaCl").unwrap();
        assert!((nacl - 58.44).abs() < 0.02);
        assert_eq!(dilution_stock_volume(10.0, 2.0, 50.0), Some(10.0));
    }
}
