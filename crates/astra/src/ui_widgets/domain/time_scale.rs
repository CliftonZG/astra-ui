//! Duration humanizer and solar-elevation helper for schedules, maps, and circadian themes.

/// Formats a duration in seconds as a compact human-readable string (`"2h 14m 05s"`).
#[must_use]
pub fn format_duration(total_seconds: u64) -> String {
    let h = total_seconds / 3_600;
    let m = (total_seconds % 3_600) / 60;
    let s = total_seconds % 60;
    if h > 0 {
        format!("{h}h {m:02}m {s:02}s")
    } else if m > 0 {
        format!("{m}m {s:02}s")
    } else {
        format!("{s}s")
    }
}

/// Estimates solar elevation angle (degrees) for circadian light/dark/warm theme switching.
///
/// `day_of_year` is `1..=365`; `solar_hour` is `0.0..24.0` local solar time.
#[must_use]
pub fn approx_solar_elevation_deg(lat_deg: f64, day_of_year: u16, solar_hour: f64) -> f64 {
    let decl_deg = -23.44 * ((360.0 / 365.0) * (f64::from(day_of_year) + 10.0)).to_radians().cos();
    let lat = lat_deg.to_radians();
    let decl = decl_deg.to_radians();
    let hour_angle = ((solar_hour - 12.0) * 15.0).to_radians();
    let sin_elev = lat.sin() * decl.sin() + lat.cos() * decl.cos() * hour_angle.cos();
    sin_elev.clamp(-1.0, 1.0).asin().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_and_estimates_day_vs_night() {
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(125), "2m 05s");
        assert_eq!(format_duration(8_045), "2h 14m 05s");
        assert!(approx_solar_elevation_deg(47.6, 172, 12.0) > 60.0);
        assert!(approx_solar_elevation_deg(47.6, 172, 0.0) < -10.0);
    }
}
