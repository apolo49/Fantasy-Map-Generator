//! Moisture transport and orographic precipitation.
//!
//! Air parcels sweep across the map along circulation-driven lanes.
//! Over water they re-equilibrate toward saturation at the local sea
//! surface temperature; ascending windward slopes cool and dump the
//! excess past the Clausius–Clapeyron carrying capacity, leaving dry
//! leeward shadows that persist until the air finds new moisture.
//!
//! Runs once per season anchor (equinoxes and solstices); monthly
//! values interpolate between adjacent anchors. Fully deterministic.

use super::calendar::WorldCalendar;
use super::circulation::{ZonalFlow, meridional_direction, surface_wind};
use crate::graph::Grid;
use crate::options::Options;

/// Magnus-Tetens coefficient a.
const MAGNUS_A: f64 = 17.625;
/// Magnus-Tetens coefficient b.
const MAGNUS_B: f64 = 243.04;
/// Saturation vapour pressure at 0 degrees C, hPa.
const MAGNUS_ES0: f64 = 6.1094;
/// Fractional relative humidity of marine boundary-layer air.
pub const MARINE_RELATIVE_HUMIDITY: f64 = 0.85;
/// Water-cell drizzle share of carried vapour per lane pass.
const WATER_DRIZZLE_FACTOR: f64 = 0.08;
/// Share of the supersaturation deficit rained out per slope step.
pub const CONDENSATION_EFFICIENCY: f64 = 0.5;
/// Millimetres of monthly precipitation per unit condensed vapour.
pub const RAIN_SCALE_MM: f64 = 14.0;

/// Saturation vapour pressure over water, hPa (Magnus-Tetens).
#[must_use]
pub fn saturation_vapour_pressure_hpa(t_celsius: f64) -> f64 {
    MAGNUS_ES0 * (MAGNUS_A * t_celsius / (t_celsius + MAGNUS_B)).exp()
}

/// One preordered sweep path across the grid.
struct Lane {
    cells: Vec<usize>,
}

fn horizontal_lane(grid: &Grid, row_start: usize, eastward: bool, columns: usize) -> Lane {
    let row_end = (row_start + columns).min(grid.cells.len());
    let mut cells: Vec<usize> = (row_start..row_end).collect();
    if !eastward {
        cells.reverse();
    }
    Lane { cells }
}

fn vertical_lane(grid: &Grid, column: usize, southward: bool, columns: usize, rows: usize) -> Lane {
    let mut cells = Vec::with_capacity(rows);
    for step in 0..rows {
        let cell_id = column + step * columns;
        if cell_id >= grid.cells.len() {
            break;
        }
        cells.push(cell_id);
    }
    if !southward {
        cells.reverse();
    }
    Lane { cells }
}

/// Convective rainfall scale: millimetres per month per hPa of local
/// saturation vapour pressure, inside a fully active convergence zone.
///
/// Calibrated so a 27-degree ocean (es ~ 35.6 hPa) under the ITCZ
/// receives ~180 mm/month, matching observed tropical ocean bands.
pub const CONVECTIVE_RAIN_MM_PER_HPA: f64 = 5.0;
/// Width of the ITCZ convective Gaussian, degrees of latitude.
const ITCZ_WIDTH_DEG: f64 = 12.0;
/// Peak of the mid-latitude storm-track term relative to the ITCZ.
const STORM_TRACK_PEAK: f64 = 0.55;
/// Baseline convective activity outside any organised envelope.
const CONVECTIVE_FLOOR: f64 = 0.12;

/// Relative convective activity for a latitude on a day of year.
///
/// Sums a Gaussian centred on the ITCZ rain band, a broader storm-
/// track ring around ±50 degrees (Ferrel-cell frontal passages), and a
/// small floor. The subtropical-high belts near ±25-35 degrees end up
/// suppressed because they sit in the troughs between the peaks —
/// which is exactly where Earth's deserts live.
#[must_use]
pub fn convective_envelope(
    calendar: &WorldCalendar,
    options: &Options,
    latitude_deg: f64,
    day_of_year: f64,
) -> f64 {
    let itcz = super::circulation::itcz_latitude(calendar, options, day_of_year);
    let itcz_term = (-((latitude_deg - itcz) / ITCZ_WIDTH_DEG).powi(2)).exp();

    let anchor = super::circulation::thermal_equator_latitude(calendar, options, day_of_year);
    let storm_distance = latitude_deg.abs() - (anchor.abs() + 50.0);
    let storm_term = STORM_TRACK_PEAK * (-(storm_distance / 13.0).powi(2)).exp();

    (itcz_term + storm_term + CONVECTIVE_FLOOR).min(1.25)
}

/// Climatological convective rainfall for one cell, mm for a month
/// whose surface temperature is `t_celsius`.
#[must_use]
pub fn convective_rainfall_mm(
    calendar: &WorldCalendar,
    options: &Options,
    latitude_deg: f64,
    day_of_year: f64,
    t_celsius: f32,
) -> f32 {
    let envelope = convective_envelope(calendar, options, latitude_deg, day_of_year);
    let capacity = saturation_vapour_pressure_hpa(f64::from(t_celsius));
    (CONVECTIVE_RAIN_MM_PER_HPA * capacity * envelope) as f32
}

/// Convective enhancement factor near the ITCZ rain band.
#[must_use]
pub fn itcz_convective_bonus(itcz_latitude_deg: f64, latitude_deg: f64) -> f64 {
    let offset = (latitude_deg - itcz_latitude_deg) / 6.0;
    1.0 + 3.5 * (-offset * offset).exp()
}

/// Nearest month index to a day of year.
fn nearest_month(calendar: &WorldCalendar, day_of_year: f64) -> usize {
    let mut best = 0;
    let mut best_distance = f64::INFINITY;
    for month_index in 0..calendar.month_count() {
        let distance = (calendar.month_midpoint_day(month_index) - day_of_year)
            .rem_euclid(calendar.orbital_period_days);
        let distance = distance.min(calendar.orbital_period_days - distance);
        if distance < best_distance {
            best_distance = distance;
            best = month_index;
        }
    }
    best
}

/// Degrees of parcel cooling per unit of terrain-height ascent.
///
/// Decoupled from the altitude-temperature mapping on purpose: the
/// 0..100 height scale compresses thousands of metres of relief, and
/// orographic condensation must respond to that relief geometrically
/// (a 45-unit ridge cools parcels by 3.6 degrees — enough to wring
/// rain from 85% relative-humidity air).
const OROGRAPHIC_COOLING_PER_UNIT: f64 = 0.08;

/// Advance one parcel over a land step, raining out on ascent.
fn land_step(
    grid: &Grid,
    current: usize,
    next: usize,
    vapour: &mut f64,
    bucket: &mut [f32],
    month_hint: usize,
) {
    let ascent =
        (f64::from(grid.cells.heights[next]) - f64::from(grid.cells.heights[current])).max(0.0);
    if ascent <= 0.0 {
        return; // level or descending: shadow persists
    }
    let cooled_temperature = f64::from(grid.climate.temperature.get(current, month_hint))
        - ascent * OROGRAPHIC_COOLING_PER_UNIT;
    let capacity = saturation_vapour_pressure_hpa(cooled_temperature);
    let deficit = *vapour - capacity;
    if deficit > 0.0 {
        let condensed = deficit * CONDENSATION_EFFICIENCY;
        *vapour -= condensed;
        bucket[current] += (condensed * RAIN_SCALE_MM) as f32;
    }
}

/// Walk one lane, updating a single season's accumulation bucket.
fn walk_lane(grid: &Grid, lane: &Lane, bucket: &mut [f32], month_hint: usize) {
    let Some(&first_cell) = lane.cells.first() else {
        return;
    };

    // Parcels start saturated to the sea surface temperature they last
    // touched; the map-edge assumption is open ocean.
    let sst = f64::from(
        grid.climate
            .sea_level_temperature
            .get(first_cell, month_hint),
    );
    let mut vapour = MARINE_RELATIVE_HUMIDITY * saturation_vapour_pressure_hpa(sst);

    for window in lane.cells.windows(2) {
        let current = window[0];
        let next = window[1];

        // Cold air carries almost nothing by saturation alone, so no
        // explicit freeze filter is needed — physics handles aridity.
        if grid.cells.heights[current] < crate::pipeline::SEA_LEVEL {
            // Water cell: re-equilibrate toward local SST capacity and
            // shed a little drizzle that keeps lakes supplied.
            let sst_local = f64::from(grid.climate.temperature.get(current, month_hint));
            let capacity = MARINE_RELATIVE_HUMIDITY * saturation_vapour_pressure_hpa(sst_local);
            vapour += CONDENSATION_EFFICIENCY * (capacity - vapour);
            bucket[current] += (vapour * WATER_DRIZZLE_FACTOR) as f32;
            continue;
        }

        land_step(grid, current, next, &mut vapour, bucket, month_hint);

        // Gentle dry-air entrainment; slow enough that a parcel can
        // cross a continent and still rain on its leeward ranges.
        vapour *= 0.999;
    }
}

/// Simulate monthly precipitation for every grid cell.
///
/// Four season anchors run full lane sweeps; each month linearly
/// interpolates its two flanking anchors by calendar position.
#[must_use]
pub fn simulate_precipitation(
    grid: &Grid,
    coordinates: &crate::pipeline::MapCoordinates,
    options: &Options,
    calendar: &WorldCalendar,
    graph_height: u32,
) -> super::ClimateField {
    let cell_count = grid.cells.len();
    let month_count = calendar.month_count();
    let columns = grid.cells_x() as usize;
    let rows = cell_count.div_ceil(columns);
    let period = calendar.orbital_period_days;

    let quarter = period / 4.0;
    let anchor_days: Vec<f64> = (0..4)
        .map(|k| (calendar.spring_equinox_day + k as f64 * quarter).rem_euclid(period))
        .collect();

    let mut seasonal_rain = vec![vec![0.0_f32; cell_count]; anchor_days.len()];

    for (anchor_index, &anchor_day) in anchor_days.iter().enumerate() {
        let bucket = &mut seasonal_rain[anchor_index];
        // Each anchor sweeps with the weather of its own season: using
        // January everywhere froze out northern-anchor rainfall.
        let month_hint = nearest_month(calendar, anchor_day);

        // Horizontal sweeps follow each row's zonal belt.
        for row in 0..rows {
            let row_start = row * columns;
            let Some(point_y) = grid.points.get(row_start).map(|p| p.y) else {
                break;
            };
            let latitude = coordinates.latitude_at(point_y, f64::from(graph_height));
            let wind = surface_wind(calendar, options, latitude, anchor_day);
            let eastward = wind.zonal_flow == ZonalFlow::Eastward;
            let lane = horizontal_lane(grid, row_start, eastward, columns);
            walk_lane(grid, &lane, bucket, month_hint);
        }

        // Vertical sweeps where the meridional cell flows steadily.
        for column in 0..columns {
            let sample_cell = (rows / 2) * columns + column;
            let Some(point_y) = grid.points.get(sample_cell).map(|p| p.y) else {
                continue;
            };
            let latitude = coordinates.latitude_at(point_y, f64::from(graph_height));
            let direction = meridional_direction(calendar, options, latitude, anchor_day);
            if direction == 0 {
                continue; // doldrums handled by convective bonus
            }
            // Meridional convention: +1 flows northward.
            let northward = direction > 0;
            let lane = vertical_lane(grid, column, !northward, columns, rows);
            walk_lane(grid, &lane, bucket, month_hint);
        }

        // ITCZ deep convection adds a genuine rain core along the band
        // (advected drizzle alone cannot build the observed equatorial
        // maximum), plus a mild multiplicative enhancement nearby.
        let anchor_itcz = super::circulation::itcz_latitude(calendar, options, anchor_day);
        for (cell_id, point) in grid.points.iter().enumerate().take(cell_count) {
            let latitude = coordinates.latitude_at(point.y, f64::from(graph_height));
            let bonus = itcz_convective_bonus(anchor_itcz, latitude);
            let convective_core = RAIN_SCALE_MM * 8.0 * (bonus - 1.0) / 3.5;
            bucket[cell_id] = (bucket[cell_id] as f64 * bonus + convective_core) as f32;

            // Climatological evaporation-convection base: the standing
            // rain that falls wherever moist warm surface air rises —
            // oceans everywhere, land in the convective envelopes. This
            // is the term Earth's ~1000 mm/yr mean actually lives on.
            let surface_temperature = grid.climate.temperature.get(cell_id, month_hint);
            bucket[cell_id] += convective_rainfall_mm(
                calendar,
                options,
                latitude,
                anchor_day,
                surface_temperature,
            );
        }
    }

    // Interpolate anchor buckets into monthly values.
    let mut field = super::ClimateField::filled(cell_count, month_count, 0.0);
    for month_index in 0..month_count {
        let day = calendar.month_midpoint_day(month_index);
        let segment_position = (day - anchor_days[0]).rem_euclid(period) / quarter;
        let lower_anchor = segment_position.floor() as usize % 4;
        let upper_anchor = (lower_anchor + 1) % 4;
        let blend = segment_position.fract();

        for (cell_id, &lower_value) in seasonal_rain[lower_anchor].iter().enumerate() {
            let value = lower_value * (1.0 - blend) as f32
                + seasonal_rain[upper_anchor][cell_id] * blend as f32;
            field.set(cell_id, month_index, value);
        }
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::climate::calendar::WorldCalendar;
    use crate::graph::Grid;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::options::Options;
    use crate::pipeline::{MapFraming, calculate_map_coordinates};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    pub(crate) const WIDTH: u32 = 400;
    pub(crate) const HEIGHT: u32 = 300;

    #[test]
    fn saturation_roughly_doubles_per_ten_degrees() {
        let at_20 = saturation_vapour_pressure_hpa(20.0);
        let at_30 = saturation_vapour_pressure_hpa(30.0);
        let ratio = at_30 / at_20;
        assert!(
            (1.6..2.2).contains(&ratio),
            "Clausius-Clapeyron ratio {ratio} outside physical band"
        );
        assert!(saturation_vapour_pressure_hpa(-30.0) < at_20 / 8.0);
    }

    fn rained_grid(seed: [u8; 32]) -> Grid {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(6000, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, "continents", WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let framing = MapFraming {
            size_percent: 80.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = Options::default();
        grid.climate = crate::climate::compute_base_fields(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            1.5,
            tests::WIDTH,
            tests::HEIGHT,
        );
        let precipitation = simulate_precipitation(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            tests::HEIGHT,
        );
        grid.climate.precipitation_mm = precipitation;
        grid
    }

    #[test]
    fn annual_rainfall_is_positive_and_deterministic() {
        let first = rained_grid([51; 32]);
        let second = rained_grid([51; 32]);
        assert_eq!(
            first.climate.precipitation_mm.values,
            second.climate.precipitation_mm.values
        );
        let total: f32 = (0..first.cells.len())
            .map(|c| first.climate.precipitation_mm.annual_mean(c))
            .sum();
        assert!(total > 0.0);
    }

    #[test]
    fn itcz_band_rains_far_more_than_the_subtropics() {
        let grid = rained_grid([52; 32]);
        let framing = MapFraming {
            size_percent: 80.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);

        let mut equatorial = vec![];
        let mut subtropical = vec![];
        for cell_id in 0..grid.cells.len() {
            let latitude =
                coordinates.latitude_at(grid.points[cell_id].y, f64::from(tests::HEIGHT));
            let annual: f32 = (0..12)
                .map(|m| grid.climate.precipitation_mm.get(cell_id, m))
                .sum();
            let is_water_cell = grid.cells.heights[cell_id] < crate::pipeline::SEA_LEVEL;
            if is_water_cell && (-5.0..5.0).contains(&latitude) {
                equatorial.push(annual);
            } else if is_water_cell && (20.0..30.0).contains(&latitude.abs()) {
                subtropical.push(annual); // open-ocean dry belts only
            }
        }
        assert!(!equatorial.is_empty() && !subtropical.is_empty());
        let wet_mean = equatorial.iter().sum::<f32>() / equatorial.len() as f32;
        let dry_mean = subtropical.iter().sum::<f32>() / subtropical.len() as f32;
        assert!(
            wet_mean > dry_mean * 1.3,
            "equatorial {wet_mean:.1} vs subtropical-ocean {dry_mean:.1}"
        );
    }

    #[test]
    fn convective_bonus_peaks_on_the_band_and_decays() {
        let on_band = itcz_convective_bonus(0.0, 0.0);
        let ten_off = itcz_convective_bonus(0.0, 10.0);
        let thirty_off = itcz_convective_bonus(0.0, 30.0);
        assert!((on_band - 4.5).abs() < 1e-9);
        assert!(ten_off < on_band && thirty_off < ten_off);
        assert!(thirty_off < 1.01);
    }

    #[test]
    fn orographic_shadow_forms_leeward_of_a_ridge() {
        // Synthetic flat world: all land at height 25 with one N-S ridge
        // down the middle at height 70. Under westerlies the lee (east)
        // half must stay drier than the windward (west) approach.
        let seed = [53; 32];
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(4000, &mut rng, seed, tests::WIDTH, tests::HEIGHT);
        let flat_heights = vec![25_u8; grid.cells.len()];
        grid.cells.heights = flat_heights;

        // Ridge along the vertical centre line.
        let columns = grid.cells_x() as usize;
        for cell_id in 0..grid.cells.len() {
            let column = cell_id % columns;
            if column == columns / 2 {
                grid.cells.heights[cell_id] = 70;
            }
        }
        // All-land world: register a single island feature so BFS and
        // classification have something consistent to read.
        markup_grid(&mut grid);

        let framing = MapFraming {
            size_percent: 80.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = Options::default();
        grid.climate = crate::climate::compute_base_fields(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            1.5,
            tests::WIDTH,
            tests::HEIGHT,
        );
        let precipitation = simulate_precipitation(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            tests::HEIGHT,
        );
        grid.climate.precipitation_mm = precipitation;

        // Compare the ridge's windward slope against its leeward flat.
        // Flat plains away from the ridge legitimately receive nothing
        // (no ascent, no ocean), so the slope is where signal lives.
        let mut windward = vec![];
        let mut leeward = vec![];
        let ridge_column = columns / 2;
        for cell_id in 0..grid.cells.len() {
            let column = cell_id % columns;
            if column.abs_diff(ridge_column) > 6 {
                continue; // keep the comparison local to the ridge
            }
            let latitude =
                coordinates.latitude_at(grid.points[cell_id].y, f64::from(tests::HEIGHT));
            if !(30.0..60.0).contains(&latitude) {
                continue;
            }
            if grid.cells.heights[cell_id] >= 70 {
                continue; // the ridge crest itself
            }
            let annual: f32 = (0..12)
                .map(|m| grid.climate.precipitation_mm.get(cell_id, m))
                .sum();
            if column < ridge_column {
                windward.push(annual);
            } else {
                leeward.push(annual);
            }
        }
        assert!(!windward.is_empty() && !leeward.is_empty());
        let west_mean = windward.iter().sum::<f32>() / windward.len() as f32;
        let east_mean = leeward.iter().sum::<f32>() / leeward.len() as f32;
        assert!(
            west_mean > east_mean,
            "westerly windward {west_mean:.2} must exceed leeward shadow {east_mean:.2}"
        );
    }
}

#[cfg(test)]
mod saturation_reference {
    use super::*;

    #[test]
    fn magnus_tetens_hits_the_steam_table() {
        // CRC handbook: 23.39 hPa at 20 C, 73.77 hPa at 45 C? (73.8 is
        // at ~45C per Antoine; Magnus within 0.5%).
        assert!((saturation_vapour_pressure_hpa(20.0) - 23.39).abs() < 0.15);
        assert!((saturation_vapour_pressure_hpa(0.0) - 6.11).abs() < 0.05);
        // Freezing point crossover sanity.
        assert!(saturation_vapour_pressure_hpa(-0.01) < saturation_vapour_pressure_hpa(0.01));
    }
}
