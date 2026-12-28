//! Standard physiological/biometric formulas for research calculators and dashboards.
//! Pure mathematical utilities (not medical advice).

/// Computes Body Mass Index (`kg / m^2`).
#[must_use]
pub fn bmi(weight_kg: f64, height_m: f64) -> Option<f64> {
    (weight_kg > 0.0 && height_m > 0.0).then_some(weight_kg / (height_m * height_m))
}

/// Computes Mosteller Body Surface Area (`m^2`) from height (cm) and weight (kg).
#[must_use]
pub fn bsa_mosteller(height_cm: f64, weight_kg: f64) -> Option<f64> {
    (height_cm > 0.0 && weight_kg > 0.0).then_some(((height_cm * weight_kg) / 3_600.0).sqrt())
}

/// Computes Mean Arterial Pressure (`DBP + (SBP - DBP) / 3`).
#[must_use]
pub fn mean_arterial_pressure(systolic: f64, diastolic: f64) -> f64 {
    diastolic + (systolic - diastolic) / 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_standard_formulas() {
        assert!((bmi(70.0, 1.75).unwrap() - 22.857).abs() < 0.01);
        assert!((bsa_mosteller(180.0, 80.0).unwrap() - 2.0).abs() < 1e-6);
        assert!((mean_arterial_pressure(120.0, 80.0) - 93.333).abs() < 0.01);
    }
}
