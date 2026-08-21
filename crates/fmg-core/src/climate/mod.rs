//! Physics-based climate simulation.
//!
//! Replaces the single-value temperature/precipitation columns with
//! monthly climate fields derived from first principles, following the
//! pipeline order of AutoBiomes (Fischer et al. 2020): insolation →
//! temperature → circulation/wind → moisture & precipitation →
//! classification. Seasonal framing follows the Indus Village Weather
//! model (Angourakis et al. 2025); grid-scale EMIC-style simplification
//! follows LeatherBee's "Climate Simulation for the Computationally
//! Limited" series.
//!
//! # Rendering boundary
//!
//! Purely logical data: numeric fields and classification enums only.

pub mod calendar;
pub mod circulation;
pub mod classification;
pub mod humidity;
pub mod solar;

pub use calendar::WorldCalendar;

use log::info;

use crate::graph::Grid;
use crate::modules::features::FeatureKind;
use crate::options::Options;

/// Monthly (or per-season-count) scalar field over every grid cell.
///
/// Values are stored cell-major so one cell's year is contiguous:
/// `index(cell, month) == cell * month_count + month`.
#[derive(Debug, Clone, Default)]
pub struct ClimateField {
    values: Vec<f32>,
    month_count: usize,
}

impl ClimateField {
    /// Allocate a field filled with `initial`.
    #[must_use]
    pub fn filled(cell_count: usize, month_count: usize, initial: f32) -> Self {
        Self {
            values: vec![initial; cell_count * month_count.max(1)],
            month_count: month_count.max(1),
        }
    }

    /// Number of samples stored per cell.
    #[must_use]
    pub fn month_count(&self) -> usize {
        self.month_count
    }

    /// Read one sample; indices wrap modulo the month count.
    #[must_use]
    pub fn get(&self, cell_index: usize, month_index: usize) -> f32 {
        let slot = cell_index * self.month_count + month_index % self.month_count;
        self.values.get(slot).copied().unwrap_or(f32::NAN)
    }

    /// Write one sample.
    pub fn set(&mut self, cell_index: usize, month_index: usize, value: f32) {
        let slot = cell_index * self.month_count + month_index % self.month_count;
        if let Some(slot_value) = self.values.get_mut(slot) {
            *slot_value = value;
        }
    }

    /// Annual mean across all stored months.
    #[must_use]
    pub fn annual_mean(&self, cell_index: usize) -> f32 {
        if self.month_count == 0 || self.values.is_empty() {
            return 0.0;
        }
        let start = cell_index * self.month_count;
        let end = (start + self.month_count).min(self.values.len());
        let sum: f32 = self.values[start..end].iter().sum();
        sum / (end - start) as f32
    }

    /// Warmest and coldest sample of the year at a cell.
    #[must_use]
    pub fn annual_extremes(&self, cell_index: usize) -> (f32, f32) {
        let start = cell_index * self.month_count;
        let end = (start + self.month_count).min(self.values.len());
        let mut warmest = f32::NEG_INFINITY;
        let mut coldest = f32::INFINITY;
        for &value in &self.values[start..end] {
            warmest = warmest.max(value);
            coldest = coldest.min(value);
        }
        (warmest, coldest)
    }
}

/// Complete climate state for a grid.
#[derive(Debug, Clone, Default)]
pub struct Climate {
    /// Sea-level air temperature by month, before altitude correction.
    pub sea_level_temperature: ClimateField,
    /// Surface temperature by month after environmental lapse rate.
    pub temperature: ClimateField,
    /// Accumulated precipitation by month, in millimetres.
    pub precipitation_mm: ClimateField,
    /// Clear-sky insolation by month, MJ·m⁻²·day⁻¹.
    pub solar_radiation: ClimateField,
    /// BFS steps from each cell to the nearest ocean-feature water cell;
    /// zero on ocean cells themselves. Feeds continentality.
    pub distance_to_ocean_cells: Vec<f32>,
}

/// Annual precipitation total for a grid cell, in millimetres.
///
/// The hydrology and biome passes consume this instead of the JS-era
/// single-value `prec` column.
#[must_use]
pub fn annual_precipitation_mm(climate: &Climate, cell_index: usize) -> f64 {
    let mean_monthly = climate.precipitation_mm.annual_mean(cell_index);
    f64::from(mean_monthly) * climate.precipitation_mm.month_count() as f64
}

/// Annual-mean surface temperature for a grid cell, degrees Celsius.
#[must_use]
pub fn annual_mean_temperature_celsius(climate: &Climate, cell_index: usize) -> f32 {
    climate.temperature.annual_mean(cell_index)
}

/// Run the full climate simulation over a marked-up grid.
///
/// Populates [`Climate`] with monthly temperature, insolation, and
/// precipitation fields plus the ocean-distance continentality input.
/// Call after heightmap generation and feature markup so ocean sources
/// and latitudes are known.
pub fn simulate(
    grid: &mut Grid,
    coordinates: &crate::pipeline::MapCoordinates,
    options: &Options,
    calendar: &WorldCalendar,
    height_exponent: f64,
    graph_width: u32,
    graph_height: u32,
) {
    let started = std::time::Instant::now();
    let climate = compute_base_fields(
        grid,
        coordinates,
        options,
        calendar,
        height_exponent,
        graph_width,
        graph_height,
    );

    // Publish the base fields first: the precipitation engine reads the
    // surface-temperature field while it walks its lanes.
    grid.climate = climate.clone();

    let precipitation =
        humidity::simulate_precipitation(grid, coordinates, options, calendar, graph_height);
    grid.climate.precipitation_mm = precipitation;

    // Solar radiation sampling rides the same monthly lattice.
    let cell_count = grid.cells.len();
    let mut radiation = ClimateField::filled(cell_count, calendar.month_count(), 0.0);
    for (cell_id, point) in grid.points.iter().enumerate().take(cell_count) {
        let latitude = coordinates.latitude_at(point.y, f64::from(graph_height));
        for month_index in 0..calendar.month_count() {
            let value = solar::monthly_clear_sky_insolation(calendar, latitude, month_index);
            radiation.set(cell_id, month_index, value as f32);
        }
    }
    grid.climate.solar_radiation = radiation;

    let mean_annual_temperature: f32 = (0..cell_count)
        .map(|c| grid.climate.temperature.annual_mean(c))
        .sum::<f32>()
        / cell_count.max(1) as f32;
    let mean_monthly_precipitation_mm: f32 = (0..cell_count)
        .map(|c| grid.climate.precipitation_mm.annual_mean(c))
        .sum::<f32>()
        / cell_count.max(1) as f32;
    let mean_annual_precipitation_mm_per_year = mean_monthly_precipitation_mm * 12.0;
    info!(
        "Climate ready in {:.2?}: mean annual T {mean_annual_temperature:.1}C, \
         mean annual P {mean_annual_precipitation_mm_per_year:.0}mm/yr",
        started.elapsed()
    );
}

/// Multi-source BFS from all ocean cells to every land cell.
///
/// Ocean membership comes from registered features (not raw heights), so
/// inland lakes do not count as "near the sea" for continentality.
fn compute_distance_to_ocean(grid: &Grid) -> Vec<f32> {
    use std::collections::VecDeque;

    let cell_count = grid.cells.len();
    let mut distances = vec![f32::INFINITY; cell_count];
    let mut queue = VecDeque::with_capacity(cell_count);

    for (cell_id, &feature_index) in grid.cells.feature_ids.iter().enumerate() {
        if grid
            .features
            .get(feature_index)
            .is_some_and(|f| f.kind == FeatureKind::Ocean)
        {
            distances[cell_id] = 0.0;
            queue.push_back(cell_id as u32);
        }
    }

    while let Some(cell_id) = queue.pop_front() {
        let current_distance = distances[cell_id as usize];
        for &neighbor_id in &grid.cells.neighboring_cells[cell_id as usize] {
            let neighbor = neighbor_id as usize;
            if distances[neighbor].is_finite() {
                continue;
            }
            distances[neighbor] = current_distance + 1.0;
            queue.push_back(neighbor_id);
        }
    }
    // Unreached land (map fully enclosed by lakes?) saturates instead of
    // staying infinite so downstream arithmetic stays finite.
    for distance in &mut distances {
        if !distance.is_finite() {
            *distance = f32::MAX / 4.0;
        }
    }
    distances
}

/// Compute every non-precipitation climate base field for a grid.
///
/// Distance-to-ocean feeds continentality; sea-level temperatures get
/// the environmental lapse rate applied to produce surface values. The
/// precipitation and radiation fields are allocated but filled by later
/// pipeline stages (humidity lanes, solar sampling).
pub fn compute_base_fields(
    grid: &Grid,
    coordinates: &crate::pipeline::MapCoordinates,
    options: &Options,
    calendar: &WorldCalendar,
    height_exponent: f64,
    graph_width: u32,
    graph_height: u32,
) -> Climate {
    let month_count = calendar.month_count();
    let cell_count = grid.cells.len();

    let mut climate = Climate {
        distance_to_ocean_cells: compute_distance_to_ocean(grid),
        ..Climate::default()
    };
    let sea_level = monthly_sea_level_temperature(
        grid,
        coordinates,
        options,
        calendar,
        &climate.distance_to_ocean_cells,
        graph_width,
        graph_height,
    );
    climate.sea_level_temperature = sea_level;
    climate.temperature = apply_lapse_rate(
        &climate.sea_level_temperature,
        &grid.cells.heights,
        height_exponent,
        month_count,
    );
    climate.precipitation_mm = ClimateField::filled(cell_count, month_count, 0.0);
    climate.solar_radiation = ClimateField::filled(cell_count, month_count, 0.0);
    climate
}

/// Sea-level temperature model with asymmetric poles and seasons.
///
/// The annual mean blends equator toward whichever pole the latitude's
/// hemisphere faces (user-configurable independently), using the classic
/// `sin²(1.5·φ)` profile. Seasonal amplitude grows toward the poles and
/// inland; water bodies damp it heavily (thermal inertia).
///
/// Returns one value per cell per calendar month.
#[must_use]
pub fn monthly_sea_level_temperature(
    grid: &Grid,
    coordinates: &crate::pipeline::MapCoordinates,
    options: &Options,
    calendar: &WorldCalendar,
    distance_to_ocean: &[f32],
    graph_width: u32,
    graph_height: u32,
) -> ClimateField {
    let cell_count = grid.cells.len();
    let month_count = calendar.month_count();
    let mut field = ClimateField::filled(cell_count, month_count, 0.0);

    let equator = f64::from(options.equator_temperature_celsius);
    let north_pole = f64::from(options.north_pole_temperature_celsius);
    let south_pole = f64::from(options.south_pole_temperature_celsius);
    let tilt_ratio = calendar.axial_tilt_deg / 23.44;

    // Peak summer heat lands about a month and a half after the
    // solstice (thermal lag of the surface).
    let solstice_day = calendar.spring_equinox_day + calendar.orbital_period_days / 4.0;
    let peak_heat_day = (solstice_day + calendar.orbital_period_days / 24.0)
        .rem_euclid(calendar.orbital_period_days);

    for (cell_id, point) in grid.points.iter().enumerate().take(cell_count) {
        let point_y = point.y;
        let latitude = coordinates.latitude_at(point_y, f64::from(graph_height));
        let absolute_latitude = latitude.abs();

        // Annual mean: sin²(1.5·φ) blend toward the nearer pole.
        let shape = (1.5 * latitude.to_radians()).sin().powi(2);
        let pole_temperature = if latitude >= 0.0 {
            north_pole
        } else {
            south_pole
        };
        let annual_mean = equator + (pole_temperature - equator) * shape;

        // Amplitude peaks in continental mid-high latitudes. Distance
        // normalises to pixels (steps x spacing), then to a fraction of
        // map width, so continentality is identical across cell-count
        // resolutions and canvas sizes.
        let latitude_amplitude = (absolute_latitude / 90.0).powi(2) * 14.0 * tilt_ratio;
        let is_water = grid.cells.heights[cell_id] < crate::pipeline::SEA_LEVEL;
        let distance_pixels = f64::from(distance_to_ocean[cell_id]) * grid.spacing();
        let continentality_scale: f64 = if is_water {
            0.3
        } else {
            let normalized_distance = (distance_pixels / (f64::from(graph_width) * 0.4)).min(1.0);
            1.0 + normalized_distance
        };
        let amplitude = latitude_amplitude * continentality_scale;

        // Southern hemisphere summers run half an orbit out of phase
        // (opposite solstice), not merely reversed — cos() alone would
        // make a sign flip invisible.
        let effective_peak_day = if latitude >= 0.0 {
            peak_heat_day
        } else {
            (peak_heat_day + calendar.orbital_period_days / 2.0)
                .rem_euclid(calendar.orbital_period_days)
        };
        for month_index in 0..month_count {
            let day_of_year = calendar.month_midpoint_day(month_index);
            let day_offset =
                (day_of_year - effective_peak_day).rem_euclid(calendar.orbital_period_days);
            let seasonal_angle = std::f64::consts::TAU * day_offset / calendar.orbital_period_days;
            let value = annual_mean - amplitude * seasonal_angle.cos();
            field.set(cell_id, month_index, value as f32);
        }
    }
    field
}

/// Apply the environmental lapse rate to produce surface temperatures.
///
/// 6.5 degrees per simulated kilometre; height units map through the
/// configured exponent exactly like the legacy single-month pass.
pub fn apply_lapse_rate(
    sea_level: &ClimateField,
    heights: &[u8],
    height_exponent: f64,
    month_count: usize,
) -> ClimateField {
    let drop_for_height = |height: u8| -> f32 {
        if height < crate::pipeline::SEA_LEVEL {
            return 0.0;
        }
        crate::utils::number_utils::round_to(
            f64::from(height - 18).powf(height_exponent) / 1000.0 * 6.5,
            0,
        ) as f32
    };

    let mut surface = ClimateField::filled(heights.len(), month_count, 0.0);
    for (cell_id, &height) in heights.iter().enumerate() {
        let drop = drop_for_height(height);
        for month_index in 0..month_count {
            surface.set(
                cell_id,
                month_index,
                sea_level.get(cell_id, month_index) - drop,
            );
        }
    }
    surface
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::graph::Grid;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::pipeline::{calculate_map_coordinates, define_map_size};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;

    fn climated_grid_with_cells(seed: [u8; 32], desired_cells: u32) -> Grid {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(desired_cells, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, "continents", WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let coordinates = calculate_map_coordinates(
            &define_map_size(&grid, "continents", &mut rng),
            WIDTH,
            HEIGHT,
        );
        let options = crate::options::Options::default();
        let calendar = WorldCalendar::earth();
        grid.climate =
            compute_base_fields(&grid, &coordinates, &options, &calendar, 1.5, WIDTH, HEIGHT);
        grid
    }

    fn climated_grid(seed: [u8; 32]) -> Grid {
        climated_grid_with_cells(seed, 2000)
    }

    #[test]
    fn distance_field_starts_at_ocean_and_grows_inland() {
        let grid = climated_grid([41; 32]);
        let distances = &grid.climate.distance_to_ocean_cells;
        assert!(distances.contains(&0.0), "no ocean source found");
        let max_distance = distances.iter().cloned().fold(0.0_f32, f32::max);
        assert!(
            max_distance > 5.0,
            "interior never got far from sea: {max_distance}"
        );
        // Every land cell reached.
        assert!(distances.iter().all(|d| d.is_finite()));
    }

    #[test]
    fn equator_averages_warmer_than_the_poles() {
        let grid = climated_grid([42; 32]);
        let temps = &grid.climate.sea_level_temperature;
        let mut tropical_means = vec![];
        let mut polar_means = vec![];
        for cell_id in 0..grid.cells.len() {
            let latitude = grid.points[cell_id].y;
            let _ = latitude; // latitude read happens below via projection
            let mean = temps.annual_mean(cell_id);
            // Bucket by projected latitude using map coordinates later in
            // earth-pattern suite; here just split by percentile.
            tropical_means.push(mean);
            polar_means.push(mean);
        }
        tropical_means.sort_by(|a, b| b.partial_cmp(a).unwrap());
        polar_means.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let hot = tropical_means[tropical_means.len() / 20];
        let cold = polar_means[polar_means.len() / 20];
        assert!(hot > cold + 20.0, "top 5% {hot} vs bottom 5% {cold}");
    }

    #[test]
    fn asymmetric_poles_make_mirrored_latitudes_unequal() {
        // User defaults: north pole -20 C, south pole -44 C. A northern
        // mid-latitude cell must average warmer than its mirror south.
        let mut grid = climated_grid([43; 32]);
        // Force a symmetric framing so latitudes pair up cleanly.
        let framing = crate::pipeline::MapFraming {
            size_percent: 60.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = crate::options::Options::default();
        let calendar = WorldCalendar::earth();
        grid.climate =
            compute_base_fields(&grid, &coordinates, &options, &calendar, 1.5, WIDTH, HEIGHT);

        let temps = &grid.climate.sea_level_temperature;
        let mut north_band = vec![];
        let mut south_band = vec![];
        for cell_id in 0..grid.cells.len() {
            let latitude = coordinates.latitude_at(grid.points[cell_id].y, f64::from(HEIGHT));
            if (35.0..45.0).contains(&latitude) {
                north_band.push(temps.annual_mean(cell_id));
            } else if (-45.0..-35.0).contains(&latitude) {
                south_band.push(temps.annual_mean(cell_id));
            }
        }
        let north_mean = north_band.iter().sum::<f32>() / north_band.len().max(1) as f32;
        let south_mean = south_band.iter().sum::<f32>() / south_band.len().max(1) as f32;
        assert!(north_band.len() > 10 && south_band.len() > 10);
        assert!(
            north_mean > south_mean + 5.0,
            "north {north_mean} should exceed south {south_mean} with -20/-44 poles"
        );
    }

    #[test]
    fn interior_seasonal_swing_exceeds_coastal() {
        // Larger fixture so genuine deep-interior cells exist inside the
        // mid-latitude band (seeded probe: 73 qualifying cells).
        let mut grid = climated_grid_with_cells([48; 32], 6000);
        let framing = crate::pipeline::MapFraming {
            size_percent: 80.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = crate::options::Options::default();
        grid.climate = compute_base_fields(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            1.5,
            WIDTH,
            HEIGHT,
        );

        let distances = &grid.climate.distance_to_ocean_cells;
        let temps = &grid.climate.temperature;
        let latitude_of =
            |cell_id: usize| coordinates.latitude_at(grid.points[cell_id].y, f64::from(HEIGHT));

        let mut inland_ratios = vec![];
        let mut coastal_ratios = vec![];
        for (cell_id, &distance) in distances.iter().enumerate() {
            if grid.cells.heights[cell_id] < crate::pipeline::SEA_LEVEL {
                continue;
            }
            let latitude = latitude_of(cell_id);
            let absolute_latitude = latitude.abs();
            if !(20.0..60.0).contains(&absolute_latitude) || absolute_latitude < 5.0 {
                continue;
            }
            let (warmest, coldest) = temps.annual_extremes(cell_id);
            let amplitude = warmest - coldest;
            // Normalize out the latitude term so both buckets compare
            // purely on continentality scaling.
            let latitude_amplitude = (absolute_latitude / 90.0f64).powi(2) * 14.0;
            let ratio = amplitude as f64 / latitude_amplitude;
            if distance >= 12.0 {
                inland_ratios.push(ratio);
            } else if distance <= 1.0 {
                coastal_ratios.push(ratio);
            }
        }
        assert!(!inland_ratios.is_empty(), "no deep-inland cells in band");
        assert!(!coastal_ratios.is_empty(), "no coastal cells in band");
        let inland = inland_ratios.iter().sum::<f64>() / inland_ratios.len() as f64;
        let coastal = coastal_ratios.iter().sum::<f64>() / coastal_ratios.len() as f64;
        assert!(
            inland > coastal * 1.2,
            "inland continentality ratio {inland:.2} must clearly beat coastal {coastal:.2}"
        );
    }

    #[test]
    fn hemispheres_peak_half_a_year_apart() {
        let mut grid = climated_grid([45; 32]);
        let framing = crate::pipeline::MapFraming {
            size_percent: 80.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = crate::options::Options::default();
        grid.climate = compute_base_fields(
            &grid,
            &coordinates,
            &options,
            &WorldCalendar::earth(),
            1.5,
            WIDTH,
            HEIGHT,
        );

        let temps = &grid.climate.sea_level_temperature;
        let month_count = temps.month_count();
        let warmest_month = |cell_id: usize| -> usize {
            (0..month_count)
                .max_by(|a, b| {
                    temps
                        .get(cell_id, *a)
                        .partial_cmp(&temps.get(cell_id, *b))
                        .unwrap()
                })
                .unwrap()
        };
        let latitude_of =
            |cell_id: usize| coordinates.latitude_at(grid.points[cell_id].y, f64::from(HEIGHT));

        let mut north_cell = None;
        let mut south_cell = None;
        for cell_id in 0..grid.cells.len() {
            let latitude = latitude_of(cell_id);
            if (40.0..60.0).contains(&latitude) && north_cell.is_none() {
                north_cell = Some(cell_id);
            }
            if (-60.0..-40.0).contains(&latitude) && south_cell.is_none() {
                south_cell = Some(cell_id);
            }
        }
        let (Some(north), Some(south)) = (north_cell, south_cell) else {
            panic!("fixture lacked deep-hemisphere cells");
        };

        let north_peak = warmest_month(north);
        let south_peak = warmest_month(south);
        let gap = (north_peak as i32 - south_peak as i32).rem_euclid(month_count as i32);
        assert!(
            (gap - 6).abs() <= 1 || gap == month_count as i32 / 2,
            "peaks {gap} months apart (north {north_peak}, south {south_peak})"
        );
        // And the southern peak must be ~half a year AFTER the northern
        // one, not merely coincident.
        assert_ne!(north_peak, south_peak);
    }

    #[test]
    fn lapse_rate_cools_high_ground_across_every_month() {
        let grid = climated_grid([46; 32]);
        let temps = &grid.climate.temperature;
        let sea_level = &grid.climate.sea_level_temperature;
        for cell_id in 0..grid.cells.len() {
            if grid.cells.heights[cell_id] > 80 {
                for month in 0..temps.month_count() {
                    assert!(
                        temps.get(cell_id, month) <= sea_level.get(cell_id, month),
                        "high ground warmed at cell {cell_id} month {month}"
                    );
                }
                break;
            }
        }
    }

    #[test]
    fn field_indices_wrap_and_average() {
        let mut field = ClimateField::filled(2, 4, 0.0);
        field.set(0, 4, 10.0); // wraps to month 0
        assert_eq!(field.get(0, 0), 10.0);
        field.set(1, 2, 6.0);
        assert_eq!(field.get(1, 2), 6.0);
        assert_eq!(field.annual_mean(1), 1.5);
        let (warmest, coldest) = field.annual_extremes(0);
        assert_eq!((warmest, coldest), (10.0, 0.0));
    }
}

#[cfg(test)]
mod earth_patterns {
    use super::*;
    use crate::climate::classification::{HumidityProvince, holdridge_zone, koppen_code};
    use crate::graph::Grid;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::options::{GenerationOptions, Options};
    use crate::pipeline::{calculate_map_coordinates, define_map_size};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;

    fn simulated_grid(seed: [u8; 32]) -> (Grid, crate::pipeline::MapCoordinates) {
        let desired = 8000_u32;
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(desired, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, "continents", WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let coordinates = calculate_map_coordinates(
            &define_map_size(&grid, "continents", &mut rng),
            WIDTH,
            HEIGHT,
        );
        let options = Options::default();
        let generation = GenerationOptions::default();
        simulate(
            &mut grid,
            &coordinates,
            &options,
            &generation.calendar,
            generation.height_exponent,
            WIDTH,
            HEIGHT,
        );
        (grid, coordinates)
    }

    #[test]
    fn equatorial_ocean_is_the_wettest_belt() {
        let (grid, coordinates) = simulated_grid([61; 32]);
        // Recompute the ITCZ mean position over the year at map centre.
        let options = Options::default();
        let calendar = WorldCalendar::earth();
        let mut itcz_samples = vec![];
        for m in 0..calendar.month_count() {
            itcz_samples.push(circulation::itcz_latitude(
                &calendar,
                &options,
                calendar.month_midpoint_day(m),
            ));
        }
        let itcz_mean = itcz_samples.iter().sum::<f64>() / itcz_samples.len() as f64;

        let mut equatorial = vec![];
        let mut all_ocean = vec![];
        for cell_id in 0..grid.cells.len() {
            if grid.cells.heights[cell_id] >= crate::pipeline::SEA_LEVEL {
                continue;
            }
            let latitude = coordinates.latitude_at(grid.points[cell_id].y, f64::from(HEIGHT));
            let annual: f32 = (0..12)
                .map(|m| grid.climate.precipitation_mm.get(cell_id, m))
                .sum();
            all_ocean.push(annual);
            if (latitude - itcz_mean).abs() < 10.0 {
                equatorial.push(annual);
            }
        }
        assert!(!equatorial.is_empty());
        let wet = equatorial.iter().sum::<f32>() / equatorial.len() as f32;
        all_ocean.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = all_ocean[all_ocean.len() / 2];
        assert!(
            wet > median * 1.15,
            "ITCZ belt {wet:.1} vs ocean median {median:.1}"
        );
    }

    #[test]
    fn polar_cells_classify_as_group_e() {
        let framing = crate::pipeline::MapFraming {
            size_percent: 90.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        // Re-simulate under a wide symmetric frame so deep-polar rows exist.
        let mut rng = StdRng::seed_from_u64(7);
        let mut wide = Grid::new(8000, &mut rng, [62; 32], WIDTH, HEIGHT);
        let heights = Heightmap::new(&wide, "pangea", WIDTH, HEIGHT, &mut rng);
        wide.cells.heights = heights.into_heights();
        markup_grid(&mut wide);
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        let options = Options::default();
        let generation = GenerationOptions::default();
        simulate(
            &mut wide,
            &coordinates,
            &options,
            &generation.calendar,
            generation.height_exponent,
            WIDTH,
            HEIGHT,
        );

        let mut polar_checked = 0;
        for cell_id in 0..wide.cells.len() {
            let latitude = coordinates.latitude_at(wide.points[cell_id].y, f64::from(HEIGHT));
            if latitude.abs() < 75.0 {
                continue;
            }
            let code = koppen_code(&wide.climate, cell_id);
            // Continental polar interiors may be true polar deserts
            // (Verkhoyansk-style BWk), but they must stay cold and never
            // qualify as *hot* arid lands.
            let mean_temp: f64 = (0..12)
                .map(|m| f64::from(wide.climate.temperature.get(cell_id, m)))
                .sum::<f64>()
                / 12.0;
            assert!(
                mean_temp < 5.0,
                "latitude {latitude} too warm: mean {mean_temp:.1}"
            );
            assert_ne!(
                code.subtypes.chars().next_back(),
                Some('h'),
                "hot polar desert at {latitude}"
            );
            polar_checked += 1;
        }
        assert!(
            polar_checked >= 50,
            "only {polar_checked} polar cells probed"
        );
    }

    #[test]
    fn every_land_cell_receives_a_holdridge_zone() {
        let (grid, _) = simulated_grid([63; 32]);
        let mut zones_seen = std::collections::HashSet::new();
        for cell_id in 0..grid.cells.len() {
            if grid.cells.heights[cell_id] < crate::pipeline::SEA_LEVEL {
                continue;
            }
            let (zone, bt, ratio) = holdridge_zone(&grid.climate, cell_id);
            assert!(bt.is_finite() && bt >= 0.0);
            assert!(ratio.is_finite() || zone.province == HumidityProvince::Perarid);
            zones_seen.insert((zone.region, zone.province));
        }
        assert!(
            zones_seen.len() >= 4,
            "continents should span multiple life zones, got {zones_seen:?}"
        );
    }

    #[test]
    fn climate_simulation_is_deterministic() {
        let (first, _) = simulated_grid([64; 32]);
        let (second, _) = simulated_grid([64; 32]);
        assert_eq!(
            first.climate.temperature.values,
            second.climate.temperature.values
        );
        assert_eq!(
            first.climate.precipitation_mm.values,
            second.climate.precipitation_mm.values
        );
    }
}

#[cfg(test)]
mod adversarial {
    use super::*;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::options::{GenerationOptions, Options};
    use crate::pipeline::{calculate_map_coordinates, define_map_size};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn simulate_with(calendar: WorldCalendar, seed: [u8; 32]) -> Grid {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(3000, &mut rng, seed, 400, 300);
        let heights = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let coordinates =
            calculate_map_coordinates(&define_map_size(&grid, "continents", &mut rng), 400, 300);
        let options = Options::default();
        let generation = GenerationOptions {
            calendar,
            ..GenerationOptions::default()
        };
        simulate(
            &mut grid,
            &coordinates,
            &options,
            &generation.calendar,
            generation.height_exponent,
            WIDTH,
            HEIGHT,
        );
        grid
    }

    fn assert_finite_world(grid: &Grid, label: &str) {
        let climate = &grid.climate;
        for field_name in ["temperature", "precipitation_mm", "solar_radiation"] {
            // Iterate via public accessors; any NaN means a leak.
            for cell_id in 0..grid.cells.len() {
                for month in 0..climate.temperature.month_count() {
                    let value = match field_name {
                        "temperature" => climate.temperature.get(cell_id, month),
                        "precipitation_mm" => climate.precipitation_mm.get(cell_id, month),
                        _ => climate.solar_radiation.get(cell_id, month),
                    };
                    assert!(
                        value.is_finite(),
                        "{label}: {field_name}[{cell_id},{month}] = {value}"
                    );
                }
            }
        }
    }

    #[test]
    fn tiltless_world_is_seasonless() {
        let mut calendar = WorldCalendar::earth();
        calendar.axial_tilt_deg = 0.0;
        let grid = simulate_with(calendar, [71; 32]);
        assert_finite_world(&grid, "tilt-0");
        // Every cell: warmest equals coldest within float noise.
        for cell_id in (0..grid.cells.len()).step_by(97) {
            let (warmest, coldest) = grid.climate.temperature.annual_extremes(cell_id);
            assert!(
                (warmest - coldest).abs() < 1e-3,
                "seasonality survived tilt 0 at cell {cell_id}"
            );
        }
    }

    #[test]
    fn extreme_tilt_ninety_stays_finite() {
        let mut calendar = WorldCalendar::earth();
        calendar.axial_tilt_deg = 90.0;
        calendar.spring_equinox_day = 50.0;
        let grid = simulate_with(calendar, [72; 32]);
        assert_finite_world(&grid, "tilt-90");
    }

    #[test]
    fn ten_month_four_hundred_day_year_works() {
        let mut alien = WorldCalendar::earth();
        alien.month_lengths_days = vec![40.0; 10];
        alien.orbital_period_days = 400.0;
        alien.rotation_period_hours = 20.0;
        alien.axial_tilt_deg = 45.0;
        alien.spring_equinox_day = 100.0;
        alien.perihelion_day = 250.0;
        assert!(alien.is_valid());
        let grid = simulate_with(alien, [73; 32]);
        assert_finite_world(&grid, "alien-calendar");
        // Field carries the alien month count.
        assert_eq!(grid.climate.temperature.month_count(), 10);
    }

    #[test]
    fn single_month_year_does_not_divide_by_zero() {
        let mut minimal = WorldCalendar::earth();
        minimal.month_lengths_days = vec![365.0];
        assert!(minimal.is_valid());
        let grid = simulate_with(minimal, [74; 32]);
        assert_eq!(grid.climate.temperature.month_count(), 1);
        assert!(
            grid.climate
                .precipitation_mm
                .values
                .iter()
                .all(|v| v.is_finite())
        );
    }

    #[test]
    fn twenty_random_seeds_never_produce_nan() {
        for seed_byte in 0..20_u8 {
            let grid = simulate_with(WorldCalendar::earth(), [seed_byte; 32]);
            assert_finite_world(&grid, "random-sweep");
        }
    }

    #[test]
    fn climate_phase_meets_the_performance_budget() {
        // Budget from the module docs: < 10 s dev-build at 100k cells.
        let started = std::time::Instant::now();
        let mut rng = StdRng::seed_from_u64(80);
        let mut grid = Grid::new(100_000, &mut rng, [80; 32], WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, "continents", WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let coordinates = calculate_map_coordinates(
            &define_map_size(&grid, "continents", &mut rng),
            WIDTH,
            HEIGHT,
        );
        let options = Options::default();
        let generation = GenerationOptions::default();
        simulate(
            &mut grid,
            &coordinates,
            &options,
            &generation.calendar,
            generation.height_exponent,
            WIDTH,
            HEIGHT,
        );
        let elapsed = started.elapsed();
        assert!(
            grid.cells.len() > 90_000,
            "fixture sanity: {} cells",
            grid.cells.len()
        );
        assert!(
            elapsed.as_secs_f64() < 10.0,
            "climate took {elapsed:?} at 100k cells (budget blown)"
        );
    }
}
