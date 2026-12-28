//! Geography & mapping math helpers: Haversine distance, bearing, DMS conversion,
//! and Web Mercator slippy-map tile projection.

const EARTH_RADIUS_KM: f64 = 6_371.008_8;

/// Geographic latitude/longitude coordinate in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl LatLon {
    #[must_use]
    pub fn new(lat: f64, lon: f64) -> Self {
        Self {
            lat: lat.clamp(-90.0, 90.0),
            lon: lon.clamp(-180.0, 180.0),
        }
    }

    /// Great-circle distance in kilometers (Haversine formula).
    #[must_use]
    pub fn distance_km(self, other: Self) -> f64 {
        let dlat = (other.lat - self.lat).to_radians();
        let dlon = (other.lon - self.lon).to_radians();
        let lat1 = self.lat.to_radians();
        let lat2 = other.lat.to_radians();
        let a = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
        2.0 * EARTH_RADIUS_KM * a.sqrt().clamp(0.0, 1.0).asin()
    }

    /// Initial forward bearing in degrees (`0.0..360.0`, north = `0`).
    #[must_use]
    pub fn initial_bearing_deg(self, other: Self) -> f64 {
        let lat1 = self.lat.to_radians();
        let lat2 = other.lat.to_radians();
        let dlon = (other.lon - self.lon).to_radians();
        let y = dlon.sin() * lat2.cos();
        let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos();
        y.atan2(x).to_degrees().rem_euclid(360.0)
    }

    /// Projects this coordinate to a Web Mercator slippy-map tile `(x, y)` at zoom `z`.
    #[must_use]
    pub fn to_mercator_tile(self, zoom: u8) -> (u32, u32) {
        let z = zoom.min(22);
        let n = 2.0_f64.powi(i32::from(z));
        let lat_rad = self.lat.clamp(-85.0511, 85.0511).to_radians();
        let x = ((self.lon + 180.0) / 360.0 * n).floor();
        let y = ((1.0 - (lat_rad.tan() + 1.0 / lat_rad.cos()).ln() / std::f64::consts::PI) * 0.5 * n)
            .floor();
        (x.clamp(0.0, n - 1.0) as u32, y.clamp(0.0, n - 1.0) as u32)
    }
}

/// Formats decimal degrees as compact DMS (`"47°36'22\"N"`).
#[must_use]
pub fn format_dms(deg: f64, is_lat: bool) -> String {
    let hemi = if is_lat {
        if deg >= 0.0 { 'N' } else { 'S' }
    } else if deg >= 0.0 {
        'E'
    } else {
        'W'
    };
    let abs = deg.abs();
    let d = abs.floor() as u32;
    let min_f = (abs - f64::from(d)) * 60.0;
    let m = min_f.floor() as u32;
    let s = ((min_f - f64::from(m)) * 60.0).round() as u32;
    format!("{d}°{m:02}'{s:02}\"{hemi}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_mercator_and_dms() {
        let seattle = LatLon::new(47.6062, -122.3321);
        let tokyo = LatLon::new(35.6762, 139.6503);
        let dist = seattle.distance_km(tokyo);
        assert!(dist > 7_600.0 && dist < 7_800.0);
        let (tx, ty) = seattle.to_mercator_tile(10);
        assert_eq!((tx, ty), (164, 357));
        assert_eq!(format_dms(47.6062, true), "47°36'22\"N");
    }
}
