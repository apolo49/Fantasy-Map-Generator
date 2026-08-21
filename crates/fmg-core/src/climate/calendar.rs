//! Configurable orbital calendar for non-Earth-like worlds.
//!
//! Every seasonal rhythm in the climate simulation derives from this
//! struct: declination amplitude comes from [`WorldCalendar::axial_tilt_deg`],
//! year length from `orbital_period_days`, day-night cycle length from
//! `rotation_period_hours`, and the month structure from explicit
//! `month_lengths_days`. The [`WorldCalendar::earth`] preset reproduces
//! real-world values exactly.

/// Astronomical and calendar configuration of a generated world.
#[derive(Debug, Clone)]
pub struct WorldCalendar {
    /// Obliquity in degrees; 0 removes all seasonality.
    pub axial_tilt_deg: f64,
    /// Length of one full day-night cycle in hours.
    pub rotation_period_hours: f64,
    /// Orbital period in days (the year length).
    pub orbital_period_days: f64,
    /// Orbital eccentricity; drives the tiny annual sun-distance wobble.
    pub orbital_eccentricity: f64,
    /// Day-of-year of the northern spring equinox (declination zero
    /// crossing, rising).
    pub spring_equinox_day: f64,
    /// Day-of-year of closest sun approach (perihelion).
    pub perihelion_day: f64,
    /// Length of each month in days; the sum defines the year.
    pub month_lengths_days: Vec<f64>,
}

impl WorldCalendar {
    /// Real-world reference calendar.
    #[must_use]
    pub fn earth() -> Self {
        Self {
            axial_tilt_deg: 23.44,
            rotation_period_hours: 24.0,
            orbital_period_days: 365.0,
            orbital_eccentricity: 0.016_7,
            spring_equinox_day: 80.5,
            perihelion_day: 3.0,
            month_lengths_days: vec![
                31.0, 28.0, 31.0, 30.0, 31.0, 30.0, 31.0, 31.0, 30.0, 31.0, 30.0, 31.0,
            ],
        }
    }

    /// Number of months in the world's year.
    #[must_use]
    pub fn month_count(&self) -> usize {
        self.month_lengths_days.len()
    }

    /// First day-of-year (0-based, fractional) of a month index.
    ///
    /// Out-of-range indices wrap around the year, so callers sampling
    /// beyond December roll into January naturally.
    #[must_use]
    pub fn month_start_day(&self, month_index: usize) -> f64 {
        let wrapped = month_index % self.month_count();
        self.month_lengths_days.iter().take(wrapped).sum()
    }

    /// Mid-point day-of-year of a month; the representative sample day.
    #[must_use]
    pub fn month_midpoint_day(&self, month_index: usize) -> f64 {
        let wrapped = month_index % self.month_count();
        self.month_start_day(wrapped) + self.month_lengths_days[wrapped] / 2.0
    }

    /// Sanity checks for user-configured calendars.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let month_total: f64 = self.month_lengths_days.iter().sum();
        (month_total - self.orbital_period_days).abs() < 0.51
            && self.orbital_period_days > 0.0
            && self.rotation_period_hours > 0.0
            && self.axial_tilt_deg >= 0.0
            && self.axial_tilt_deg <= 90.0
    }

    /// Fraction of the day lit for a latitude and declination, `0..=1`.
    ///
    /// Polar day clamps to 1, polar night to 0.
    #[must_use]
    pub fn daylight_fraction(&self, latitude_deg: f64, declination_deg: f64) -> f64 {
        let cosine_term = -latitude_deg.to_radians().tan() * declination_deg.to_radians().tan();
        if cosine_term <= -1.0 {
            return 1.0;
        }
        if cosine_term >= 1.0 {
            return 0.0;
        }
        cosine_term.acos() / std::f64::consts::PI
    }

    /// Length of the lit portion of a day, in hours.
    #[must_use]
    pub fn day_length_hours(&self, latitude_deg: f64, declination_deg: f64) -> f64 {
        self.daylight_fraction(latitude_deg, declination_deg) * self.rotation_period_hours
    }

    /// Index of the season containing a month, cycling `0..seasons`.
    ///
    /// Season 0 begins at the spring equinox, so on Earth with four
    /// seasons month 0 (January) lands in late winter.
    #[must_use]
    pub fn season_of_month(&self, month_index: usize, season_count: usize) -> usize {
        let midpoint = self.month_midpoint_day(month_index);
        let days_since_equinox =
            (midpoint - self.spring_equinox_day).rem_euclid(self.orbital_period_days);
        let season_length = self.orbital_period_days / season_count.max(1) as f64;
        ((days_since_equinox / season_length).floor() as usize) % season_count.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn earth_calendar_matches_real_months() {
        let calendar = WorldCalendar::earth();
        assert_eq!(calendar.month_count(), 12);
        // January starts on day 0; its midpoint is day 15.5.
        assert!((calendar.month_midpoint_day(0) - 15.5).abs() < 0.01);
        // February midpoint: 31 days in, half of 28 = day 45.
        assert!((calendar.month_midpoint_day(1) - 45.0).abs() < 0.01);
        assert!(calendar.is_valid());
    }

    #[test]
    fn day_length_scales_with_rotation_period() {
        let mut slow_world = WorldCalendar::earth();
        slow_world.rotation_period_hours = 48.0;
        let declination = 0.0;
        // Equatorial equinox: half the cycle is lit.
        assert!((slow_world.day_length_hours(0.0, declination) - 24.0).abs() < 0.01);
        // Earth reference stays 12 hours under the same geometry.
        assert!((WorldCalendar::earth().day_length_hours(0.0, declination) - 12.0).abs() < 0.01);
    }

    #[test]
    fn seasons_cycle_from_the_equinox_anchor() {
        let calendar = WorldCalendar::earth();
        // Month midpoints decide membership: March's midpoint (day ~75)
        // precedes the equinox (~80.5), so April opens season 0.
        assert_eq!(calendar.season_of_month(3, 4), 0);
        // June's midpoint precedes the solstice, so it is still spring;
        // July belongs to season 1.
        assert_eq!(calendar.season_of_month(5, 4), 0);
        assert_eq!(calendar.season_of_month(6, 4), 1);
        // Two-season worlds split hot/cold halves cleanly.
        assert_eq!(calendar.season_of_month(3, 2), 0);
        assert_eq!(calendar.season_of_month(8, 2), 0);
        assert_eq!(calendar.season_of_month(11, 2), 1);
    }

    #[test]
    fn alien_year_with_ten_forty_day_months_is_consistent() {
        let alien = WorldCalendar {
            axial_tilt_deg: 45.0,
            rotation_period_hours: 20.0,
            orbital_period_days: 400.0,
            orbital_eccentricity: 0.05,
            spring_equinox_day: 100.0,
            perihelion_day: 250.0,
            month_lengths_days: vec![40.0; 10],
        };
        assert_eq!(alien.month_count(), 10);
        assert!((alien.month_midpoint_day(3) - 140.0).abs() < 0.01);
        assert!(alien.is_valid());
        // Extreme tilt doubles Earth's declination swing at the solstice
        // (equinox + quarter orbit = day 200).
        let peak_declination = alien.axial_tilt_deg
            * (std::f64::consts::TAU * (200.0 - alien.spring_equinox_day)
                / alien.orbital_period_days)
                .sin();
        assert!((peak_declination - 45.0).abs() < 0.5);
    }

    #[test]
    fn invalid_calendars_are_rejected() {
        let mut broken = WorldCalendar::earth();
        broken.orbital_period_days = 300.0; // months sum to 365
        assert!(!broken.is_valid());
        let mut tilted = WorldCalendar::earth();
        tilted.axial_tilt_deg = 120.0;
        assert!(!tilted.is_valid());
    }
}
