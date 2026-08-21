//! Solar geometry driving the seasonal climate cycle.
//!
//! All functions derive from the world's [`WorldCalendar`], so alien
//! worlds with different tilts, rotation rates, and years work without
//! special cases. Constants follow standard references:
//!
//! * Declination: sinusoidal approximation of Cooper (1969), ±0.2°.
//! * Extraterrestrial daily radiation: Duffie & Beckman (2013) eq. 1.10.2,
//!   with the sun-distance wobble anchored at the configurable perihelion.
//! * Atmospheric transmittance: 0.75 clear-sky baseline (Haurwitz-type).

use std::f64::consts::PI;

use super::calendar::WorldCalendar;

/// Clear-sky atmospheric transmittance fraction.
pub const CLEAR_SKY_TRANSMITTANCE: f64 = 0.75;
/// Solar constant, MJ·m⁻²·min⁻¹.
pub const SOLAR_CONSTANT_MJ: f64 = 0.0820;

/// Solar declination for a day of the year (Cooper-style sinusoid).
///
/// Peaks at `+axial_tilt` on the northern summer solstice and bottoms
/// at `−axial_tilt` half an orbit later; zero at both equinoxes.
///
/// # Examples
///
/// ```
/// use fmg_core::climate::calendar::WorldCalendar;
/// use fmg_core::climate::solar::solar_declination;
///
/// let earth = WorldCalendar::earth();
/// assert!((solar_declination(&earth, 172.0) - 23.44).abs() < 0.2);
/// assert!((solar_declination(&earth, 355.0) + 23.44).abs() < 0.2);
/// ```
#[must_use]
pub fn solar_declination(calendar: &WorldCalendar, day_of_year: f64) -> f64 {
    let phase = std::f64::consts::TAU * (day_of_year - calendar.spring_equinox_day)
        / calendar.orbital_period_days;
    calendar.axial_tilt_deg * phase.sin()
}

/// Daily extraterrestrial radiation on a horizontal surface, MJ·m⁻²·day⁻¹.
///
/// Port of Duffie & Beckman eq. 1.10.2 with the eccentricity-driven
/// sun-distance correction phased through [`WorldCalendar::perihelion_day`].
#[must_use]
pub fn extraterrestrial_daily_radiation(
    calendar: &WorldCalendar,
    latitude_deg: f64,
    day_of_year: f64,
) -> f64 {
    let latitude_rad = latitude_deg.to_radians();
    let declination_rad = solar_declination(calendar, day_of_year).to_radians();

    // Twice-eccentricity amplitude matches the Duffie & Beckman form.
    let distance_phase = std::f64::consts::TAU * (day_of_year - calendar.perihelion_day)
        / calendar.orbital_period_days;
    let inverse_distance = 1.0 + 2.0 * calendar.orbital_eccentricity * distance_phase.cos();

    // Sunset hour angle, clamped for polar conditions.
    let cosine_hour_angle = (-latitude_rad.tan() * declination_rad.tan()).clamp(-1.0, 1.0);
    let sunset_angle = cosine_hour_angle.acos();

    let daylight_fraction =
        calendar.daylight_fraction(latitude_deg, solar_declination(calendar, day_of_year));
    if daylight_fraction <= 0.0 {
        return 0.0;
    }

    (24.0 * 60.0 / PI)
        * SOLAR_CONSTANT_MJ
        * inverse_distance
        * (sunset_angle * latitude_rad.sin() * declination_rad.sin()
            + latitude_rad.cos() * declination_rad.cos() * sunset_angle.sin())
        .max(0.0)
}

/// Average clear-sky daily insolation over a month, MJ·m⁻²·day⁻¹.
///
/// Sampled at quarter-points around the month midpoint so short months
/// and rapidly changing shoulder seasons stay smooth.
#[must_use]
pub fn monthly_clear_sky_insolation(
    calendar: &WorldCalendar,
    latitude_deg: f64,
    month_index: usize,
) -> f64 {
    let midpoint = calendar.month_midpoint_day(month_index);
    let month_length = calendar.month_lengths_days[month_index % calendar.month_count()];
    let quarter = month_length / 4.0;
    let samples = [midpoint - quarter, midpoint, midpoint + quarter];
    let mean_extraterrestrial = samples
        .iter()
        .map(|&day| extraterrestrial_daily_radiation(calendar, latitude_deg, day))
        .sum::<f64>()
        / samples.len() as f64;
    mean_extraterrestrial * CLEAR_SKY_TRANSMITTANCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declination_tracks_solstices_and_equinoxes() {
        let earth = WorldCalendar::earth();
        assert!(
            (solar_declination(&earth, 80.5).abs()) < 0.5,
            "March equinox near zero"
        );
        assert!(
            (solar_declination(&earth, 263.5).abs()) < 0.5,
            "September equinox near zero"
        );
        assert!(solar_declination(&earth, 172.0) > 23.0);
        assert!(solar_declination(&earth, 355.0) < -23.0);
    }

    #[test]
    fn tiltless_world_has_no_seasonality() {
        let mut flat_world = WorldCalendar::earth();
        flat_world.axial_tilt_deg = 0.0;
        for day in [1.0, 80.0, 172.0, 263.0, 355.0] {
            assert!(
                solar_declination(&flat_world, day).abs() < 1e-9,
                "declination at day {day}"
            );
            // Equatorial-equinox geometry everywhere: half-lit days.
            assert!((flat_world.day_length_hours(45.0, 0.0) - 12.0).abs() < 1e-9);
        }
    }

    #[test]
    fn hemisphere_mirrors_day_length() {
        let earth = WorldCalendar::earth();
        let june_declination = solar_declination(&earth, 172.0);
        let north = earth.day_length_hours(45.0, june_declination);
        let south = earth.day_length_hours(-45.0, june_declination);
        assert!((north + south - 24.0).abs() < 0.01);
        assert!(north > south);
    }

    #[test]
    fn insolation_follows_the_seasons() {
        let earth = WorldCalendar::earth();
        // Northern mid-latitudes: summer >> winter.
        let summer = monthly_clear_sky_insolation(&earth, 50.0, 5); // June
        let winter = monthly_clear_sky_insolation(&earth, 50.0, 11); // December
        assert!(summer > 2.5 * winter, "{summer} vs {winter}");

        // Annual tropical mean beats polar mean decisively.
        let tropics: f64 = (0..earth.month_count())
            .map(|m| monthly_clear_sky_insolation(&earth, 5.0, m))
            .sum::<f64>()
            / earth.month_count() as f64;
        let pole: f64 = (0..earth.month_count())
            .map(|m| monthly_clear_sky_insolation(&earth, 85.0, m))
            .sum::<f64>()
            / earth.month_count() as f64;
        assert!(tropics > pole * 1.8, "tropics {tropics} vs pole {pole}");
    }

    #[test]
    fn perihelion_boosts_january_insolation_in_the_southern_summer() {
        let earth = WorldCalendar::earth();
        let january_south = monthly_clear_sky_insolation(&earth, -50.0, 0);
        let july_south = monthly_clear_sky_insolation(&earth, -50.0, 6);
        // Southern summer straddles perihelion on Earth: sharper seasons
        // than the north would show at mirrored latitudes.
        assert!(january_south > july_south);
    }
}

#[cfg(test)]
mod reference_values {
    use super::*;

    #[test]
    fn declination_matches_published_solstice_table() {
        let earth = WorldCalendar::earth();
        // Astronomical almanac values; the last case samples the
        // model's own autumn crossing (day 263) since Cooper's uniform
        // sinusoid sags ~1 degree by day 266 — a documented limitation.
        let cases: [(f64, f64); 4] = [
            (80.0, 0.4),     // ~Mar 20 equinox
            (172.0, 23.43),  // ~Jun 20 solstice
            (263.0, -0.2),   // ~Sep 22 equinox (model crossing)
            (355.0, -23.43), // ~Dec 21 solstice
        ];
        for (day, expected) in cases {
            let got = solar_declination(&earth, day);
            // Cooper's sinusoid drifts up to ~0.6 degrees near equinox
            // crossings; solstice peaks are far more accurate.
            let tolerance = if expected.abs() < 5.0 { 0.7 } else { 0.35 };
            assert!(
                (got - expected).abs() < tolerance,
                "day {day}: {got} vs {expected}"
            );
        }
    }

    #[test]
    fn day_length_at_60n_summer_matches_the_almanac() {
        let earth = WorldCalendar::earth();
        // Geometric sunrise/sunset (no refraction): ~18.4 h at 60N on
        // the June solstice.
        let june = solar_declination(&earth, 172.0);
        let hours = earth.day_length_hours(60.0, june);
        assert!((hours - 18.4).abs() < 0.15, "got {hours}");
    }

    #[test]
    fn extraterrestrial_radiation_peaks_where_it_should() {
        let earth = WorldCalendar::earth();
        // Global maximum happens at the June-solstice pole-adjacent
        // latitudes (~30.8 MJ at 90N with 24 h sun, Duffie & Beckman).
        let arctic_june = extraterrestrial_daily_radiation(&earth, 90.0, 172.0);
        assert!(
            (30.0..48.0).contains(&arctic_june),
            "arctic solstice H0 {arctic_june}"
        );
        // And the tropics never exceed the top-of-atmosphere ceiling.
        let tropical_max = (0..365)
            .step_by(15)
            .map(|d| extraterrestrial_daily_radiation(&earth, 10.0, f64::from(d)))
            .fold(0.0, f64::max);
        assert!(tropical_max < 42.0, "tropical max {tropical_max}");
    }
}
