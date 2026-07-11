//! Solar position and sunrise/sunset times.
//!
//! Pure math — no network, no external data, no platform code. Accurate to
//! roughly ±2 minutes for latitudes below 66° on dates away from the solstices.
//! Polar cases (midnight sun, polar night) are detected and returned explicitly.
//!
//! Algorithm: NOAA Solar Calculator spreadsheet (Jean Meeus, "Astronomical
//! Algorithms" 2nd edition, chapters 25 and 27).

use std::f64::consts::PI;

fn rad(d: f64) -> f64 {
    d * PI / 180.0
}
fn deg(r: f64) -> f64 {
    r * 180.0 / PI
}

/// Sunrise and sunset for one location and date, in fractional hours UTC.
#[derive(Debug, Clone, Copy)]
pub struct SunTimes {
    /// Hours past UTC midnight. `None` when the sun stays up or down all day.
    pub sunrise_utc: Option<f64>,
    /// Hours past UTC midnight. `None` when the sun stays up or down all day.
    pub sunset_utc: Option<f64>,
    /// Sun above the horizon the entire day (midnight sun). Part of the computed
    /// result; not read by the current scheduler, which treats a missing
    /// sunrise/sunset by falling back to the fixed-clock curve.
    #[allow(dead_code)]
    pub polar_day: bool,
    /// Sun below the horizon the entire day (polar night). See `polar_day`.
    #[allow(dead_code)]
    pub polar_night: bool,
}

/// Julian Day Number for a Gregorian calendar date (midnight UT = integer + 0.5).
///
/// Valid for dates on or after 1582-10-15. `to_julian_day(2000, 1, 1)` returns
/// 2451544.5 (J2000 at noon UT is 2451545.0).
pub fn to_julian_day(year: i32, month: u32, day: u32) -> f64 {
    let (mut y, mut m) = (year, month as i32);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = (y as f64 / 100.0).floor() as i64;
    let b = 2 - a + a / 4;
    (365.25 * (y as f64 + 4716.0)).floor()
        + (30.6001 * (m as f64 + 1.0)).floor()
        + day as f64
        + b as f64
        - 1524.5
}

/// Sunrise and sunset for a location on the date given by Julian Day `jd`.
///
/// `lat_deg`: latitude in degrees, positive = north, negative = south.
/// `lon_deg`: longitude in degrees, positive = east, negative = west.
/// `jd`: Julian Day for the desired date (obtain from `to_julian_day`).
///
/// Returns times in fractional hours UTC (e.g. 6.5 = 06:30 UTC).
/// Polar conditions — sun stays above or below the horizon all day — are
/// reported in `polar_day`/`polar_night` with `sunrise_utc`/`sunset_utc = None`.
pub fn sun_times(lat_deg: f64, lon_deg: f64, jd: f64) -> SunTimes {
    let t = (jd - 2451545.0) / 36525.0;

    // Geometric mean longitude of the sun (degrees, 0–360).
    let l0 = (280.46646 + t * (36000.76983 + t * 0.0003032)).rem_euclid(360.0);

    // Geometric mean anomaly of the sun (degrees).
    let m_deg = 357.52911 + t * (35999.05029 - t * 0.0001537);
    let m = rad(m_deg);

    // Eccentricity of Earth's orbit.
    let e = 0.016708634 - t * (0.000042037 + t * 0.0000001267);

    // Equation of center (degrees).
    let c = m.sin() * (1.914602 - t * (0.004817 + t * 0.000014))
        + (2.0 * m).sin() * (0.019993 - t * 0.000101)
        + (3.0 * m).sin() * 0.000289;

    // Sun's apparent longitude corrected for nutation (degrees).
    let omega = 125.04 - 1934.136 * t;
    let lambda = l0 + c - 0.00569 - 0.00478 * rad(omega).sin();

    // Corrected obliquity of the ecliptic (degrees).
    let epsilon0 = 23.0 + 26.0 / 60.0 + 21.448 / 3600.0
        - t * (46.8150 / 3600.0 + t * (0.00059 / 3600.0 - t * 0.001813 / 3600.0));
    let epsilon = rad(epsilon0 + 0.00256 * rad(omega).cos());

    // Sun's declination (radians).
    let delta = (epsilon.sin() * rad(lambda).sin()).asin();

    // Equation of time (minutes). The factor-of-4 converts degrees to minutes
    // (Earth rotates 360° in 24 h = 1° per 4 min).
    let l0r = rad(l0);
    let y_eot = (epsilon / 2.0).tan().powi(2);
    let eq_time_min = 4.0
        * deg(y_eot * (2.0 * l0r).sin() - 2.0 * e * m.sin()
            + 4.0 * e * y_eot * m.sin() * (2.0 * l0r).cos()
            - 0.5 * y_eot * y_eot * (4.0 * l0r).sin()
            - 1.25 * e * e * (2.0 * m).sin());

    // Solar noon in minutes from midnight UTC.
    let noon_min = 720.0 - 4.0 * lon_deg - eq_time_min;

    // Hour angle at sunrise/sunset. 90.833° accounts for atmospheric refraction
    // (~0.57°) and the solar disc radius (~0.27°).
    let lat = rad(lat_deg);
    let cos_ha = rad(90.833).cos() / (lat.cos() * delta.cos()) - lat.tan() * delta.tan();

    if cos_ha < -1.0 {
        return SunTimes {
            sunrise_utc: None,
            sunset_utc: None,
            polar_day: true,
            polar_night: false,
        };
    }
    if cos_ha > 1.0 {
        return SunTimes {
            sunrise_utc: None,
            sunset_utc: None,
            polar_day: false,
            polar_night: true,
        };
    }

    let ha = deg(cos_ha.acos());
    SunTimes {
        sunrise_utc: Some((noon_min - 4.0 * ha) / 60.0),
        sunset_utc: Some((noon_min + 4.0 * ha) / 60.0),
        polar_day: false,
        polar_night: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn julian_day_j2000_epoch() {
        // J2000 is 2000-01-01 at noon TT ≈ 2451545.0 JD.
        // Midnight on 2000-01-01 should give 2451544.5.
        let jd = to_julian_day(2000, 1, 1);
        assert!((jd - 2451544.5).abs() < 0.001, "JD = {jd}");
    }

    #[test]
    fn equator_on_spring_equinox_rises_near_six_utc() {
        // At the equator on the equinox, sunrise ≈ 06:00 UTC, sunset ≈ 18:00 UTC.
        let jd = to_julian_day(2024, 3, 20);
        let t = sun_times(0.0, 0.0, jd);
        let rise = t.sunrise_utc.expect("no polar condition at equator");
        let set = t.sunset_utc.expect("no polar condition at equator");
        assert!((rise - 6.0).abs() < 0.3, "equator sunrise {rise:.2}h UTC");
        assert!((set - 18.0).abs() < 0.3, "equator sunset {set:.2}h UTC");
    }

    #[test]
    fn london_summer_solstice_long_day() {
        // London (51.5°N, 0°E) on the 2024 summer solstice.
        // Reference: sunrise ≈ 03:42 UTC, sunset ≈ 20:21 UTC.
        let jd = to_julian_day(2024, 6, 21);
        let t = sun_times(51.5, 0.0, jd);
        let rise = t.sunrise_utc.expect("not polar at 51.5°N");
        let set = t.sunset_utc.expect("not polar at 51.5°N");
        assert!(
            (rise - 3.7).abs() < 0.4,
            "London summer sunrise {rise:.2}h UTC"
        );
        assert!(
            (set - 20.35).abs() < 0.4,
            "London summer sunset {set:.2}h UTC"
        );
    }

    #[test]
    fn london_winter_solstice_short_day() {
        // London (51.5°N, 0°E) on the 2024 winter solstice.
        // Reference: sunrise ≈ 08:04 UTC, sunset ≈ 15:57 UTC.
        let jd = to_julian_day(2024, 12, 21);
        let t = sun_times(51.5, 0.0, jd);
        let rise = t.sunrise_utc.expect("not polar at 51.5°N in winter");
        let set = t.sunset_utc.expect("not polar at 51.5°N in winter");
        assert!(
            (rise - 8.07).abs() < 0.4,
            "London winter sunrise {rise:.2}h UTC"
        );
        assert!(
            (set - 15.95).abs() < 0.4,
            "London winter sunset {set:.2}h UTC"
        );
    }

    #[test]
    fn polar_day_at_high_latitude_in_summer() {
        // 70°N is well above the Arctic Circle; on the summer solstice the sun
        // never sets.
        let jd = to_julian_day(2024, 6, 21);
        let t = sun_times(70.0, 0.0, jd);
        assert!(
            t.polar_day,
            "should be polar day at 70°N on summer solstice"
        );
        assert!(t.sunrise_utc.is_none());
    }

    #[test]
    fn polar_night_at_high_latitude_in_winter() {
        // 70°N on the winter solstice: sun stays below the horizon all day.
        let jd = to_julian_day(2024, 12, 21);
        let t = sun_times(70.0, 0.0, jd);
        assert!(
            t.polar_night,
            "should be polar night at 70°N on winter solstice"
        );
        assert!(t.sunset_utc.is_none());
    }

    #[test]
    fn southern_hemisphere_seasons_are_reversed() {
        // Sydney (33.9°S) should have a long day on December 21 (southern summer).
        let jd = to_julian_day(2024, 12, 21);
        let t_summer = sun_times(-33.9, 151.2, jd);
        // Sydney summer: sunrise ≈ 19:00 UTC (previous day), sunset ≈ 09:15 UTC
        // — just check that daylight is long (> 13 hours)
        if let (Some(rise), Some(set)) = (t_summer.sunrise_utc, t_summer.sunset_utc) {
            let day_len = set - rise;
            assert!(
                day_len > 13.0,
                "Sydney summer day should be long ({day_len:.1}h)"
            );
        }
    }
}
