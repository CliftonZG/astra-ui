//! Personal and business finance math helpers (compound growth, loan PMT, CAGR).

/// Computes compound future value `principal * (1 + rate / n)^(n * years)`.
#[must_use]
pub fn compound_value(principal: f64, annual_rate: f64, compounds_per_year: u32, years: f64) -> f64 {
    let n = f64::from(compounds_per_year.max(1));
    principal * (1.0 + annual_rate / n).powf(n * years.max(0.0))
}

/// Computes fixed monthly loan payment (principal & interest).
#[must_use]
pub fn monthly_payment(principal: f64, annual_rate: f64, months: u32) -> f64 {
    if months == 0 {
        return 0.0;
    }
    let r = annual_rate / 12.0;
    if r == 0.0 {
        return principal / f64::from(months);
    }
    let pow = (1.0 + r).powf(f64::from(months));
    principal * (r * pow) / (pow - 1.0)
}

/// Computes Compound Annual Growth Rate (CAGR) over `years`.
#[must_use]
pub fn cagr(start: f64, end: f64, years: f64) -> Option<f64> {
    if start <= 0.0 || end <= 0.0 || years <= 0.0 {
        return None;
    }
    Some((end / start).powf(1.0 / years) - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_compound_pmt_and_cagr() {
        let fv = compound_value(1_000.0, 0.05, 1, 2.0);
        assert!((fv - 1_102.5).abs() < 1e-6);
        let pmt = monthly_payment(12_000.0, 0.0, 12);
        assert!((pmt - 1_000.0).abs() < 1e-6);
        let rate = cagr(100.0, 121.0, 2.0).unwrap();
        assert!((rate - 0.1).abs() < 1e-6);
    }
}
