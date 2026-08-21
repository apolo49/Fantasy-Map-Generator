//! Three-cell global circulation: Hadley / Ferrel / Polar.
//!
//! Surface wind belts are positioned relative to the intertropical
//! convergence zone (ITCZ), whose latitude tracks the subsolar point
//! with a seasonal lag and damping, plus a small permanent shift toward
//! whichever pole the configuration keeps warmer (asymmetric pole
//! temperatures therefore nudge the whole circulation).
//!
//! Belt layout on each hemisphere, measured outward from the ITCZ:
//! `0..30°` trade winds (easterly), `30..60°` westerlies,
//! `>60°` polar easterlies.

use super::calendar::WorldCalendar;
use crate::options::Options;

/// Days of thermal lag between peak insolation and peak ITCZ response.
const THERMAL_LAG_DAYS: f64 = 40.0;
/// Damping applied to the ITCZ rain-band swing.
const ITCZ_DAMPING: f64 = 0.7;
/// Much tighter damping for the belt-anchoring thermal equator: zonal
/// belts stay near the geographic equator all year while the rain band
/// migrates widely above them.
const THERMAL_EQUATOR_DAMPING: f64 = 0.28;
/// Degrees the thermal equator shifts per degree-Celsius pole gap.
const POLE_GAP_SHIFT_PER_C: f64 = 0.2;

/// Which way the surface wind blows along a latitude circle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonalFlow {
    /// Blowing toward the east (westerly wind, from the west).
    Eastward,
    /// Blowing toward the west (easterly wind, from the east).
    Westward,
}

/// Named surface belt a latitude/month pair falls into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindBelt {
    /// Tropical easterlies flanking the ITCZ.
    TradeWinds,
    /// Mid-latitude westerlies of the Ferrel cell.
    Westerlies,
    /// Cold high-latitude easterlies of the polar cell.
    PolarEasterlies,
}

/// Zonal flow plus the belt that produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SurfaceWind {
    /// Direction along the latitude circle.
    pub zonal_flow: ZonalFlow,
    /// Originating belt.
    pub belt: WindBelt,
}

/// ITCZ latitude for a day of year — the *rain band*.
///
/// Wide seasonal swing (heavily damped declination with thermal lag),
/// offset toward the warmer pole. Drives precipitation convergence in
/// CL4; wind belts deliberately do NOT follow it (see
/// [`thermal_equator_latitude`]).
#[must_use]
pub fn itcz_latitude(calendar: &WorldCalendar, options: &Options, day_of_year: f64) -> f64 {
    let lagged_day = (day_of_year - THERMAL_LAG_DAYS).rem_euclid(calendar.orbital_period_days);
    let lagged_declination = super::solar::solar_declination(calendar, lagged_day);

    let pole_gap =
        f64::from(options.north_pole_temperature_celsius - options.south_pole_temperature_celsius);
    let warm_shift = (pole_gap * POLE_GAP_SHIFT_PER_C).clamp(-8.0, 8.0);

    lagged_declination * ITCZ_DAMPING + warm_shift
}

/// Thermal-equator latitude anchoring the surface wind belts.
///
/// Small wobble only: on Earth the subtropical highs stay near ±30°
/// year-round even though the ITCZ rain band migrates far more.
#[must_use]
pub fn thermal_equator_latitude(
    calendar: &WorldCalendar,
    options: &Options,
    day_of_year: f64,
) -> f64 {
    let declination = super::solar::solar_declination(calendar, day_of_year);

    let pole_gap =
        f64::from(options.north_pole_temperature_celsius - options.south_pole_temperature_celsius);
    let warm_shift = (pole_gap * POLE_GAP_SHIFT_PER_C).clamp(-8.0, 8.0);

    declination * THERMAL_EQUATOR_DAMPING + warm_shift
}

/// Surface wind for a latitude on a day of year.
///
/// Belts are measured from the thermal equator: `0..30°` trade winds
/// (easterly), `30..60°` westerlies, beyond that polar easterlies — so
/// mid-latitude westerlies hold their ground through the seasons.
#[must_use]
pub fn surface_wind(
    calendar: &WorldCalendar,
    options: &Options,
    latitude_deg: f64,
    day_of_year: f64,
) -> SurfaceWind {
    let anchor = thermal_equator_latitude(calendar, options, day_of_year);
    let distance_from_anchor = latitude_deg - anchor;

    let (belt, zonal_flow) = if distance_from_anchor.abs() < 30.0 {
        (WindBelt::TradeWinds, ZonalFlow::Westward)
    } else if distance_from_anchor.abs() < 60.0 {
        (WindBelt::Westerlies, ZonalFlow::Eastward)
    } else {
        (WindBelt::PolarEasterlies, ZonalFlow::Westward)
    };

    SurfaceWind { zonal_flow, belt }
}

/// Meridional surface flow direction: `+1` toward the north, `-1`
/// toward the south, `0` inside the doldrums.
///
/// Hadley and polar cells feed the ITCZ (equatorward); the Ferrel cell
/// flows poleward between the horse latitudes and the polar front.
/// The calm doldrums band is centered on the ITCZ itself.
#[must_use]
pub fn meridional_direction(
    calendar: &WorldCalendar,
    options: &Options,
    latitude_deg: f64,
    day_of_year: f64,
) -> i8 {
    let anchor = thermal_equator_latitude(calendar, options, day_of_year);
    let itcz = itcz_latitude(calendar, options, day_of_year);
    let distance_from_itcz = latitude_deg - itcz;
    if distance_from_itcz.abs() < 5.0 {
        return 0; // doldrums: rising air at the rain band
    }
    let distance_from_anchor = latitude_deg - anchor;
    if distance_from_anchor.abs() < 30.0 {
        // Tropical Hadley branch: surface flow converges on the ITCZ.
        return if distance_from_itcz > 0.0 { -1 } else { 1 };
    }
    // Ferrel / polar cells: flow away from the subtropical highs.
    if distance_from_anchor > 0.0 { 1 } else { -1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earth_options() -> Options {
        Options::default()
    }

    #[test]
    fn july_belts_stack_in_order_north_of_a_northern_itcz() {
        let calendar = WorldCalendar::earth();
        let options = earth_options();
        let july = 200.0;

        assert!(
            itcz_latitude(&calendar, &options, july) > 0.0,
            "July ITCZ sits north"
        );

        let trades = surface_wind(&calendar, &options, 10.0, july);
        assert_eq!(trades.belt, WindBelt::TradeWinds);
        assert_eq!(trades.zonal_flow, ZonalFlow::Westward);

        let westerlies = surface_wind(&calendar, &options, 45.0, july);
        assert_eq!(westerlies.belt, WindBelt::Westerlies);
        assert_eq!(westerlies.zonal_flow, ZonalFlow::Eastward);

        let polar = surface_wind(&calendar, &options, 80.0, july);
        assert_eq!(polar.belt, WindBelt::PolarEasterlies);
        assert_eq!(polar.zonal_flow, ZonalFlow::Westward);
    }

    #[test]
    fn southern_hemisphere_mirrors_belts() {
        let calendar = WorldCalendar::earth();
        let options = earth_options();
        // January: southern summer pushes the ITCZ south of the equator.
        let january = 15.0;
        assert!(itcz_latitude(&calendar, &options, january) < 5.0);

        let mid_latitude = surface_wind(&calendar, &options, -45.0, january);
        assert_eq!(mid_latitude.belt, WindBelt::Westerlies);
        assert_eq!(mid_latitude.zonal_flow, ZonalFlow::Eastward);
    }

    #[test]
    fn itcz_drifts_toward_the_summer_hemisphere() {
        let calendar = WorldCalendar::earth();
        let options = earth_options();
        let northern_summer = itcz_latitude(&calendar, &options, 200.0);
        let southern_summer = itcz_latitude(&calendar, &options, 20.0);
        assert!(
            northern_summer > southern_summer + 10.0,
            "drift {northern_summer} vs {southern_summer}"
        );
    }

    #[test]
    fn asymmetric_poles_shift_the_annual_mean_itcz() {
        let calendar = WorldCalendar::earth();
        let warm_north = earth_options(); // north -20 vs south -44
        let mut warm_south = warm_north.clone();
        warm_south.north_pole_temperature_celsius = -44;
        warm_south.south_pole_temperature_celsius = -20;

        let mean_for = |options: &Options| {
            (0..12)
                .map(|m| {
                    let day = calendar.month_midpoint_day(m);
                    itcz_latitude(&calendar, options, day)
                })
                .sum::<f64>()
                / 12.0
        };
        let north_warm_mean = mean_for(&warm_north);
        let south_warm_mean = mean_for(&warm_south);
        assert!(
            north_warm_mean > south_warm_mean,
            "ITCZ should sit toward the warmer pole: {north_warm_mean} vs {south_warm_mean}"
        );
    }

    #[test]
    fn tiltless_world_pins_the_itcz_year_round() {
        let mut flat = WorldCalendar::earth();
        flat.axial_tilt_deg = 0.0;
        let options = earth_options();
        let first = itcz_latitude(&flat, &options, 1.0);
        for day in [90.0, 180.0, 270.0, 360.0] {
            assert!((itcz_latitude(&flat, &options, day) - first).abs() < 0.01);
        }
    }

    #[test]
    fn meridional_flow_feeds_the_itcz_then_pushes_poleward() {
        let calendar = WorldCalendar::earth();
        let options = earth_options();
        let day = 200.0;
        let itcz = itcz_latitude(&calendar, &options, day);

        let just_equatorward = meridional_direction(&calendar, &options, itcz - 10.0, day);
        assert_eq!(just_equatorward, 1); // southern Hadley branch feeds north
        let just_poleward = meridional_direction(&calendar, &options, itcz + 10.0, day);
        assert_eq!(just_poleward, -1); // northern branch feeds south

        let ferrel = meridional_direction(&calendar, &options, itcz + 40.0, day);
        assert_eq!(ferrel, 1); // Ferrel cell flows poleward

        let doldrums = meridional_direction(&calendar, &options, itcz + 2.0, day);
        assert_eq!(doldrums, 0);
    }
}
