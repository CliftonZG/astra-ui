//! Measurement with uncertainty (`value ± error`) formatting and error propagation
//! for physics, chemistry, and experimental lab GUIs.

/// Experimental value paired with its absolute standard uncertainty.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    pub value: f64,
    pub error: f64,
}

impl Measurement {
    #[must_use]
    pub fn new(value: f64, error: f64) -> Self {
        Self {
            value,
            error: error.abs(),
        }
    }

    /// Quadrature propagation for addition/subtraction: `sqrt(e1^2 + e2^2)`.
    #[must_use]
    pub fn checked_add(self, other: Self) -> Self {
        Self::new(self.value + other.value, (self.error.powi(2) + other.error.powi(2)).sqrt())
    }

    /// Quadrature propagation for multiplication using relative uncertainties.
    #[must_use]
    pub fn checked_mul(self, other: Self) -> Self {
        let val = self.value * other.value;
        let rel_a = if self.value == 0.0 { 0.0 } else { self.error / self.value };
        let rel_b = if other.value == 0.0 { 0.0 } else { other.error / other.value };
        Self::new(val, val.abs() * (rel_a.powi(2) + rel_b.powi(2)).sqrt())
    }

    /// Formats the measurement rounded consistently to the uncertainty's decimal precision.
    #[must_use]
    pub fn format(self) -> String {
        if self.error == 0.0 || !self.error.is_finite() {
            return format!("{} ± {}", self.value, self.error);
        }
        let exp = self.error.log10().floor() as i32;
        let dec = (-exp).max(0) as usize;
        format!("{:.dec$} ± {:.dec$}", self.value, self.error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn propagates_and_formats_measurement_uncertainty() {
        let a = Measurement::new(10.0, 0.3);
        let b = Measurement::new(5.0, 0.4);
        let sum = a.checked_add(b);
        assert!((sum.value - 15.0).abs() < 1e-9);
        assert!((sum.error - 0.5).abs() < 1e-9);
        assert_eq!(sum.format(), "15.0 ± 0.5");
    }
}
