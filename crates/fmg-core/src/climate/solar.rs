//! Solar geometry driving the seasonal climate cycle.
//!
//! All functions are pure latitude/date mathematics with no map state,
//! so they are trivially testable against known Earth values. Constants
//! follow standard references:
//!
//! * Declination: Cooper (1969) approximation, ±0.2° of true value.
//! * Extraterrestrial daily radiation: Duffie & Beckman (2013) eq. 1.10.2.
//! * Atmospheric transmittance: 0.75 clear-sky baseline (Haurwitz-type).

use std::f64::consts::PI;

/// Earth axial tilt in degrees.
pub const AXIAL_TILT_DEG: f64 = 23.44;
/// Solar constant, MJ·m⁻²·min⁻¹.
pub const SOLAR_CONSTANT_MJ: f64 = 0.0820;
/// Clear-sky atmospheric transmittance fraction.
pub const CLEAR_SKY_TRANSMITTANCE: f64 = 0.75;
/// Mid-point day-of-year for each month (non-leap year).
const MONTH_MIDPOINT_DAY: [f64; 12] = [
    16.0, 45.5, 75.0, 105.5, 135.0, 166.0, 196.5, 227.5, 258.0, 288.5, 319.0, 349.5,
];

/// Solar declination for a day of the year (Cooper 1969).
///
/// # Arguments
///
/// * `day_of_year` - Fractional day number, 1-based (1 = January 1st)
///
/// # Examples
///
/// ```
/// use fmg_core::climate::solar::solar_declination;
///
/// let june_solstice = solar_declination(172.0);
/// assert!((june_solstice - 23.44).abs() < 0.2);
/// let december_solstice = solar_declination(355.0);
/// assert!((december_solstice + 23.44).abs() < 0.2);
/// ```
#[must_use]
pub fn solar_declination(day_of_year: f64) -> f64 {
    let radians = 2.0 * PI * (284.0 + day_of_year) / 365.0;
    AXIAL_TILT_DEG * radians.sin()
}

/// Day length in hours for a latitude and declination.
///
/// Polar day/night clamp to 24 h / 0 h exactly.
///
/// # Examples
///
/// ```
/// use fmg_core::climate::solar::{day_length_hours, solar_declination};
///
/// // Equator sees ~12 h days year-round.
/// assert!((day_length_hours(0.0, solar_declination(172.0)) - 12.0).abs() < 0.1);
/// // Bremen's long summer day.
/// let bremen_summer = day_length_hours(53.0, solar_declination(172.0));
/// assert!((bremen_summer - 17.0).abs() < 0.5);
/// ```
#[must_use]
pub fn day_length_hours(latitude_deg: f64, declination_deg: f64) -> f64 {
    let latitude_rad = latitude_deg.to_radians();
    let declination_rad = declination_deg.to_radians();

    // Hour angle at sunrise/sunset: cos(ωs) = −tan φ · tan δ.
    let cosine_term = -latitude_rad.tan() * declination_rad.tan();
    if cosine_term <= -1.0 {
        return 24.0; // midnight sun
    }
    if cosine_term >= 1.0 {
        return 0.0; // polar night
    }
    2.0 * cosine_term.acos().to_degrees() / 15.0
}

/// Mid-point day-of-year for a month index (0 = January).
#[must_use]
pub fn month_midpoint_day(month_index: usize) -> f64 {
    MONTH_MIDPOINT_DAY[month_index.clamp(0, 11)]
}

/// Daily extraterrestrial radiation on a horizontal surface, MJ·m⁻²·day⁻¹.
///
/// Port of Duffie & Beckman eq. 1.10.2; the clear-sky variant multiplies
/// by [`CLEAR_SKY_TRANSMITTANCE`].
#[must_use]
pub fn extraterrestrial_daily_radiation(latitude_deg: f64, day_of_year: f64) -> f64 {
    let latitude_rad = latitude_deg.to_radians();
    let declination_rad = solar_declination(day_of_year).to_radians();

    // Relative earth-sun distance correction.
    let inverse_distance = 1.0 + 0.033 * (2.0 * PI * day_of_year / 365.0).cos();
    // Sunset hour angle, clamped for polar conditions.
    let cosine_hour_angle = (-latitude_rad.tan() * declination_rad.tan()).clamp(-1.0, 1.0);
    let sunset_angle = cosine_hour_angle.acos();

    let daily_total = (24.0 * 60.0 / PI)
        * SOLAR_CONSTANT_MJ
        * inverse_distance
        * (sunset_angle * latitude_rad.sin() * declination_rad.sin()
            + latitude_rad.cos() * declination_rad.cos() * sunset_angle.sin());
    daily_total.max(0.0)
}

/// Average clear-sky daily insolation over a month, MJ·m⁻²·day⁻¹.
///
/// Sampled at three points through the month to smooth the rapidly
/// changing shoulder seasons.
#[must_use]
pub fn monthly_clear_sky_insolation(latitude_deg: f64, month_index: usize) -> f64 {
    let midpoint = month_midpoint_day(month_index);
    let samples = [midpoint - 7.0, midpoint, midpoint + 7.0];
    let mean_extraterrestrial = samples
        .iter()
        .map(|&day| extraterrestrial_daily_radiation(latitude_deg, day))
        .sum::<f64>()
        / samples.len() as f64;
    mean_extraterrestrial * CLEAR_SKY_TRANSMITTANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declination_tracks_solstices_and_equinoxes() {
        assert!(
            (solar_declination(80.5).abs()) < 0.5,
            "March equinox near zero"
        );
        assert!(
            (solar_declination(263.5).abs()) < 0.5,
            "September equinox near zero"
        );
        assert!(solar_declination(172.0) > 23.0);
        assert!(solar_declination(355.0) < -23.0);
    }

    #[test]
    fn day_length_clamps_in_polar_regions() {
        let december = solar_declination(355.0);
        assert_eq!(day_length_hours(89.0, december), 0.0);
        let june = solar_declination(172.0);
        assert_eq!(day_length_hours(89.0, june), 24.0);
    }

    #[test]
    fn hemisphere_mirrors_day_length() {
        let june = solar_declination(172.0);
        let north = day_length_hours(45.0, june);
        let south = day_length_hours(-45.0, june);
        assert!((north + south - 24.0).abs() < 0.01);
        assert!(north > south);
    }

    #[test]
    fn insolation_follows_the_seasons() {
        // Northern mid-latitudes: summer >> winter.
        let summer = monthly_clear_sky_insolation(50.0, 5); // June
        let winter = monthly_clear_sky_insolation(50.0, 11); // December
        assert!(summer > 2.5 * winter, "{summer} vs {winter}");

        // Annual tropical mean beats polar mean.
        let tropics: f64 = (0..12)
            .map(|m| monthly_clear_sky_insolation(5.0, m))
            .sum::<f64>()
            / 12.0;
        let pole: f64 = (0..12)
            .map(|m| monthly_clear_sky_insolation(85.0, m))
            .sum::<f64>()
            / 12.0;
        assert!(tropics > pole * 1.8, "tropics {tropics} vs pole {pole}");
    }
}
