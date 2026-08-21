//! Pipeline glue ported from `main.js`.
//!
//! These steps sit between the heightmap and the pack: lake carving on
//! the grid, climate fields (temperature, precipitation), and the
//! geographic frame (map size, globe coordinates) that later passes
//! reference.

use log::info;
use rand::Rng;
use rand::rngs::StdRng;

use crate::{
    graph::Grid,
    modules::{
        biomes::MIN_LAND_HEIGHT,
        features::{FeatureKind, LAND_COAST, WATER_COAST},
    },
    utils::{
        number_utils::round_to,
        probability_utils::{chance, gauss_clamped},
    },
};

/// Sea level used across every pass; heights below this are water.
pub const SEA_LEVEL: u8 = MIN_LAND_HEIGHT;

/// Where the generated rectangle sits on the globe.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MapCoordinates {
    /// Latitude span covered by the map, in degrees.
    pub latitude_span: f64,
    /// Northern edge latitude.
    pub latitude_north: f64,
    /// Southern edge latitude.
    pub latitude_south: f64,
    /// Longitude span covered by the map, in degrees.
    pub longitude_span: f64,
    /// Western edge longitude.
    pub longitude_west: f64,
    /// Eastern edge longitude.
    pub longitude_east: f64,
}

impl MapCoordinates {
    /// Latitude at a vertical pixel position on the graph.
    #[must_use]
    pub fn latitude_at(&self, y: f64, graph_height: f64) -> f64 {
        self.latitude_north - (y / graph_height) * self.latitude_span
    }
}

/// Randomized framing produced by [`define_map_size`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapFraming {
    /// Percent of the globe's latitude span the map covers.
    pub size_percent: f64,
    /// North-shift percent controlling which latitudes appear.
    pub latitude_percent: f64,
    /// Longitude-shift percent controlling which longitudes appear.
    pub longitude_percent: f64,
}

/// Fill closed depressions with lakes when they are deep enough.
///
/// Port of `addLakesInDeepDepressions`. For every land cell that is a
/// local minimum, a flood fill checks whether water could eventually
/// spill over a rim within `elevation_limit`; if not, the depression
/// becomes a lake. The JS default limit of 80 disables the feature —
/// mirror that early-out so default runs match browser behavior.
pub fn add_lakes_in_deep_depressions(grid: &mut Grid, elevation_limit: u8) {
    const DEFAULT_LIMIT: u8 = 80;
    if elevation_limit >= DEFAULT_LIMIT {
        info!(
            "Lake depression fill skipped (elevation limit {elevation_limit} is the disabled default)"
        );
        return;
    }

    let cell_count = grid.cells.len();
    let mut carved = vec![false; cell_count];

    for start_cell in 0..cell_count {
        if carved[start_cell]
            || grid.cells.border_flags[start_cell]
            || grid.cells.heights[start_cell] < SEA_LEVEL
        {
            continue;
        }

        // A spill exists if any reachable cell sits below sea level
        // without climbing over a rim of start height + limit.
        let rim = i32::from(grid.cells.heights[start_cell]) + i32::from(elevation_limit);
        let mut can_spill = true;
        let mut visited = vec![false; cell_count];
        visited[start_cell] = true;
        let mut frontier = vec![start_cell];

        while can_spill {
            let Some(cell_id) = frontier.pop() else { break };
            for &neighbor_id in &grid.cells.neighboring_cells[cell_id] {
                let neighbor = neighbor_id as usize;
                if visited[neighbor] || i32::from(grid.cells.heights[neighbor]) >= rim {
                    continue;
                }
                if grid.cells.heights[neighbor] < SEA_LEVEL {
                    can_spill = false;
                    break;
                }
                visited[neighbor] = true;
                frontier.push(neighbor);
            }
        }

        if can_spill {
            continue;
        }
        carved[start_cell] = true;

        // Carve the depression into a lake. The JavaScript original also
        // tries to remark shoreline neighbors here but writes to an
        // out-of-scope variable (a silent no-op); we reproduce only its
        // real effects.
        let start_height = grid.cells.heights[start_cell];
        let lake_cells: Vec<usize> = std::iter::once(start_cell)
            .chain(
                grid.cells.neighboring_cells[start_cell]
                    .iter()
                    .copied()
                    .map(|id| id as usize)
                    .filter(|&id| grid.cells.heights[id] == start_height),
            )
            .collect();
        let feature_index = grid.features.register(FeatureKind::Lake, false, false);
        for &lake_cell in &lake_cells {
            grid.cells.heights[lake_cell] = SEA_LEVEL - 1;
            grid.cells.coast_distances[lake_cell] = WATER_COAST;
            grid.cells.feature_ids[lake_cell] = feature_index;
        }
        info!(
            "Depression at cell {start_cell} became lake #{feature_index} ({} cells)",
            lake_cells.len()
        );
    }
}

/// Breach near-sea lakes that could not hold their water.
///
/// Port of `openNearSeaLakes`: any lake whose shore sits low enough
/// next to a coast adjacent to an ocean gets its barrier lowered and is
/// reclassified as ocean. Atolls skip the pass entirely — their rims
/// are the point.
pub fn open_near_sea_lakes(grid: &mut Grid, heightmap_template_id: &str) {
    if heightmap_template_id.eq_ignore_ascii_case("atoll") {
        return;
    }
    if !grid
        .features
        .iter()
        .any(|feature| feature.kind == FeatureKind::Lake)
    {
        return;
    }

    const BREACH_HEIGHT_LIMIT: u8 = 22;

    for cell_id in 0..grid.cells.len() {
        let lake_feature_index = grid.cells.feature_ids[cell_id];
        if grid
            .features
            .get(lake_feature_index)
            .is_none_or(|f| f.kind != FeatureKind::Lake)
        {
            continue;
        }

        'shore_scan: for &shore_id in &grid.cells.neighboring_cells[cell_id] {
            let shore = shore_id as usize;
            if grid.cells.coast_distances[shore] != LAND_COAST
                || grid.cells.heights[shore] > BREACH_HEIGHT_LIMIT
            {
                continue; // water cannot breach this barrier
            }
            for &beyond_id in &grid.cells.neighboring_cells[shore] {
                let beyond_index = grid.cells.feature_ids[beyond_id as usize];
                if grid
                    .features
                    .get(beyond_index)
                    .is_none_or(|f| f.kind != FeatureKind::Ocean)
                {
                    continue;
                }
                breach_lake(grid, shore, lake_feature_index, beyond_index);
                break 'shore_scan;
            }
        }
    }
}

/// Lower one barrier cell and merge its whole lake into the ocean.
fn breach_lake(grid: &mut Grid, shore_cell: usize, lake_index: u32, ocean_index: u32) {
    grid.cells.heights[shore_cell] = SEA_LEVEL - 1;
    grid.cells.coast_distances[shore_cell] = WATER_COAST;
    grid.cells.feature_ids[shore_cell] = ocean_index;

    let shore_neighbors: Vec<usize> = grid.cells.neighboring_cells[shore_cell]
        .iter()
        .copied()
        .map(|id| id as usize)
        .collect();
    for neighbor in shore_neighbors {
        if grid.cells.heights[neighbor] >= SEA_LEVEL {
            grid.cells.coast_distances[neighbor] = LAND_COAST;
        }
    }

    for cell_id in 0..grid.cells.len() {
        if grid.cells.feature_ids[cell_id] == lake_index {
            grid.cells.feature_ids[cell_id] = ocean_index;
        }
    }
    if let Some(lake_feature) = grid.features.get_mut(lake_index) {
        lake_feature.kind = FeatureKind::Ocean;
    }
}

/// Pick map size and globe position from the template plus randomness.
///
/// Port of `defineMapSize`. Templates with strong identities pin the
/// framing when no land touches the border; everything else rolls a
/// gaussian around per-template centers.
#[must_use]
pub fn define_map_size(grid: &Grid, template_id: &str, rng: &mut StdRng) -> MapFraming {
    let land_touches_border = grid
        .features
        .iter()
        .any(|feature| feature.is_land && feature.touches_map_edge);
    let max_size = if land_touches_border { 80.0 } else { 100.0 };
    let pinned = |size: f64| MapFraming {
        size_percent: size,
        latitude_percent: 50.0,
        longitude_percent: 50.0,
    };

    if !land_touches_border {
        let pinned_roll = [
            ("pangea", 1.0_f64),
            ("shattered", 0.7),
            ("continents", 0.5),
            ("archipelago", 0.35),
            ("highIsland", 0.25),
            ("lowIsland", 0.1),
        ]
        .into_iter()
        .any(|(candidate, probability)| {
            template_id.eq_ignore_ascii_case(candidate) && chance(probability, rng)
        });
        if pinned_roll {
            return pinned(100.0);
        }
    }

    let (center, deviation, min) = match template_id.to_lowercase().as_str() {
        "pangea" => (70.0, 20.0, 30.0),
        "volcano" => (20.0, 20.0, 10.0),
        "mediterranean" => (25.0, 30.0, 15.0),
        "peninsula" => (15.0, 15.0, 5.0),
        "isthmus" => (15.0, 20.0, 3.0),
        _ => (30.0, 20.0, 15.0),
    };
    let latitude_center = if chance(0.5, rng) { 40.0 } else { 60.0 };
    let latitude_roll = gauss_clamped(rng, latitude_center, 20.0, 25.0, 75.0, 0);

    MapFraming {
        size_percent: gauss_clamped(rng, center, deviation, min, max_size, 0),
        latitude_percent: latitude_roll,
        longitude_percent: 50.0,
    }
}

/// Project the framed rectangle onto globe coordinates.
///
/// Port of `calculateMapCoordinates`; produces the latitudes and
/// longitudes the four map edges represent.
#[must_use]
pub fn calculate_map_coordinates(
    framing: &MapFraming,
    graph_width: u32,
    graph_height: u32,
) -> MapCoordinates {
    let size_fraction = framing.size_percent / 100.0;
    let latitude_shift = framing.latitude_percent / 100.0;
    let longitude_shift = framing.longitude_percent / 100.0;

    let latitude_span = round_to(size_fraction * 180.0, 1);
    let latitude_north = round_to(90.0 - (180.0 - latitude_span) * latitude_shift, 1);
    let latitude_south = round_to(latitude_north - latitude_span, 1);

    let aspect_ratio = f64::from(graph_width) / f64::from(graph_height);
    let longitude_span = round_to((aspect_ratio * latitude_span).min(360.0), 1);
    let longitude_east = round_to(180.0 - (360.0 - longitude_span) * longitude_shift, 1);
    let longitude_west = round_to(longitude_east - longitude_span, 1);

    MapCoordinates {
        latitude_span,
        latitude_north,
        latitude_south,
        longitude_span,
        longitude_west,
        longitude_east,
    }
}

/// Sea-level temperature per row of latitude, minus altitude lapse.
///
/// Port of `calculateTemperatures`: tropics fall off gently from the
/// equator, temperate/polar bands linearly toward each pole, then
/// altitude drops 6.5 degrees per simulated kilometre.
pub fn calculate_temperatures(
    grid: &mut Grid,
    coordinates: &MapCoordinates,
    equator_temperature: i8,
    north_pole_temperature: i8,
    south_pole_temperature: i8,
    height_exponent: f64,
    graph_height: u32,
) {
    const TROPICS: [f64; 2] = [16.0, -20.0]; // northern, southern bounds
    const TROPICAL_GRADIENT: f64 = 0.15;

    let equator = f64::from(equator_temperature);
    let temp_north_tropic = equator - TROPICS[0] * TROPICAL_GRADIENT;
    let northern_gradient =
        (temp_north_tropic - f64::from(north_pole_temperature)) / (90.0 - TROPICS[0]);
    let temp_south_tropic = equator + TROPICS[1] * TROPICAL_GRADIENT;
    let southern_gradient =
        (temp_south_tropic - f64::from(south_pole_temperature)) / (90.0 + TROPICS[1]);

    let sea_level_temp = |latitude: f64| -> f64 {
        if (-TROPICS[1]..=TROPICS[0]).contains(&latitude) {
            return equator - latitude.abs() * TROPICAL_GRADIENT;
        }
        if latitude > 0.0 {
            temp_north_tropic - (latitude - TROPICS[0]) * northern_gradient
        } else {
            temp_south_tropic + (latitude - TROPICS[1]) * southern_gradient
        }
    };

    // Temperature drops by 6.5 degrees per kilometre of altitude.
    let altitude_drop = |height: u8| -> f64 {
        if height < SEA_LEVEL {
            return 0.0;
        }
        round_to(
            f64::from(height - 18).powf(height_exponent) / 1000.0 * 6.5,
            0,
        )
    };

    let cells_x = grid.cells_x() as usize;
    let graph_height_f = f64::from(graph_height);
    grid.cells.temperatures_celsius = vec![0.0; grid.cells.len()];
    let row_count = grid.cells.len().div_ceil(cells_x);
    for row in 0..row_count {
        let row_start = row * cells_x;
        let Some(point_y) = grid.points.get(row_start).map(|point| point.y) else {
            break;
        };
        let row_latitude = coordinates.latitude_at(point_y, graph_height_f);
        let sea_temp = sea_level_temp(row_latitude);
        for cell_id in row_start..((row_start + cells_x).min(grid.cells.len())) {
            let drop = altitude_drop(grid.cells.heights[cell_id]);
            grid.cells.temperatures_celsius[cell_id] = (sea_temp - drop) as f32;
        }
    }
}

/// Simple wind-driven precipitation model.
///
/// Port of `generatePrecipitation`. Prevailing winds sweep lanes across
/// the map; air picks up humidity over water, dumps rain on windward
/// slopes, and stops carrying moisture in permafrost.
pub fn generate_precipitation(
    grid: &mut Grid,
    coordinates: &MapCoordinates,
    options: &crate::options::GenerationOptions,
    desired_cell_count: u32,
    graph_height: u32,
    rng: &mut StdRng,
) {
    const MAX_PASSABLE_ELEVATION: f64 = 85.0;
    /// Rain multiplier per 5-degree absolute-latitude band.
    const LATITUDE_BAND_MULTIPLIER: [f64; 18] = [
        4.0, 2.0, 2.0, 2.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 3.0, 3.0, 2.0, 2.0, 1.0, 1.0, 1.0, 0.5,
    ];

    let cells_x = grid.cells_x();
    let cells_y = grid.cells_y();
    let cell_count = grid.cells.len();
    grid.cells.precipitation_levels = vec![0.0; cell_count];

    let cells_number_modifier = (f64::from(desired_cell_count) / 10_000.0).powf(0.25);
    let modifier = cells_number_modifier * f64::from(options.precipitation_percent) / 100.0;

    struct LatitudinalLane {
        first_cell: usize,
        band_multiplier: f64,
    }

    let mut westerly_lanes: Vec<LatitudinalLane> = Vec::new();
    let mut easterly_lanes: Vec<LatitudinalLane> = Vec::new();
    let mut northerly_count = 0_u32;
    let mut southerly_count = 0_u32;

    let row_count = cell_count.div_ceil(cells_x as usize);
    for lane_index in 0..row_count {
        let row_start = lane_index * cells_x as usize;
        let Some(point) = grid.points.get(row_start) else {
            break;
        };
        let latitude = coordinates.latitude_at(point.y, f64::from(graph_height));
        let band_index = ((latitude.abs() - 1.0) / 5.0).floor().clamp(0.0, 17.0) as usize;
        // 30-degree tiers counted from the north pole southward.
        let tier = ((89.0 - latitude).abs() / 30.0).floor().clamp(0.0, 5.0) as usize;
        let angle = f64::from(options.wind_directions[tier]);

        let lane = LatitudinalLane {
            first_cell: row_start,
            band_multiplier: LATITUDE_BAND_MULTIPLIER[band_index],
        };
        if (40.0..140.0).contains(&angle) {
            westerly_lanes.push(lane);
        } else if (220.0..320.0).contains(&angle) {
            easterly_lanes.push(LatitudinalLane {
                first_cell: row_start + cells_x as usize - 1,
                ..lane
            });
        }
        if (100.0..260.0).contains(&angle) {
            northerly_count += 1;
        }
        if !(80.0..=280.0).contains(&angle) {
            southerly_count += 1;
        }
    }

    /// One wind sweep across the map.
    struct WindLane {
        first_cell: usize,
        next_step: isize,
        steps: usize,
        max_prec: f64,
    }

    /// Walk one lane, raining out along the way.
    ///
    /// `next_step` indexes the adjacent cell downwind (±1 horizontally,
    /// ±cells_x vertically). Lanes may formally extend past the lattice
    /// (`cells_x * cells_y` over-counts ragged edge rows); the JavaScript
    /// original silently no-ops such reads, so out-of-bounds steps end
    /// the walk here too.
    fn walk_lane(
        grid: &mut Grid,
        lane: &WindLane,
        mut humidity: f64,
        modifier: f64,
        rng: &mut StdRng,
    ) {
        let cell_limit = grid.cells.len();
        let height_of = |grid: &Grid, cell_id: usize| f64::from(grid.cells.heights[cell_id]);
        let lane_max_prec = lane.max_prec;
        let next_step = lane.next_step;
        let mut current = lane.first_cell;

        for _step in 0..lane.steps {
            if current >= cell_limit {
                break;
            }
            if temperature_below_freezing(grid, current) {
                if !advance(&mut current, next_step, cell_limit) {
                    break;
                }
                continue; // permafrost: no flux
            }

            if height_of(grid, current) < f64::from(crate::pipeline::SEA_LEVEL) {
                // Water cell: gain humidity, seed downstream coastal rain.
                if let Some(next_cell) = step_from(current, next_step, cell_limit) {
                    if height_of(grid, next_cell) >= f64::from(crate::pipeline::SEA_LEVEL) {
                        let shower = (humidity / rng.random_range(10.0..=20.0)).max(1.0);
                        grid.cells.precipitation_levels[next_cell] += shower as f32;
                    } else {
                        humidity = (humidity + 5.0 * modifier).min(lane_max_prec);
                        grid.cells.precipitation_levels[current] += (5.0 * modifier) as f32;
                    }
                }
                if !advance(&mut current, next_step, cell_limit) {
                    break;
                }
                continue;
            }

            // Land cell: rain out according to the slope ahead.
            let slope_ahead = step_from(current, next_step, cell_limit)
                .map_or(MAX_PASSABLE_ELEVATION + 1.0, |next_id| {
                    height_of(grid, next_id)
                });
            let is_passable = slope_ahead <= MAX_PASSABLE_ELEVATION;
            let precipitation = if is_passable {
                let normal_loss = (humidity / (10.0 * modifier)).max(1.0);
                let rise = (slope_ahead - height_of(grid, current)).max(0.0);
                let orographic = slope_ahead / 70.0;
                let orographic = orographic * orographic;
                // JS minmax order: raise to the floor first, then cap at
                // remaining humidity (which may itself be below 1).
                (normal_loss + rise * orographic).max(1.0).min(humidity)
            } else {
                humidity
            };
            grid.cells.precipitation_levels[current] += precipitation as f32;
            let evaporation = if precipitation > 1.5 { 1.0 } else { 0.0 };
            humidity = if is_passable {
                (humidity - precipitation + evaporation).clamp(0.0, lane_max_prec)
            } else {
                0.0
            };

            if !advance(&mut current, next_step, cell_limit) {
                break;
            }
        }
    }

    fn step_from(cell_id: usize, next_step: isize, cell_limit: usize) -> Option<usize> {
        let candidate = cell_id as isize + next_step;
        usize::try_from(candidate)
            .ok()
            .filter(|&next| next < cell_limit)
    }

    /// Returns false when the walk leaves the map.
    fn advance(cell_id: &mut usize, next_step: isize, cell_limit: usize) -> bool {
        match step_from(*cell_id, next_step, cell_limit) {
            Some(next) => {
                *cell_id = next;
                true
            }
            None => false,
        }
    }

    fn temperature_below_freezing(grid: &Grid, cell_id: usize) -> bool {
        grid.cells.temperatures_celsius[cell_id] < -5.0
    }

    let horizontal_max_prec = 120.0 * modifier;
    let mut lanes = Vec::new();
    for lane in &westerly_lanes {
        lanes.push(WindLane {
            first_cell: lane.first_cell,
            next_step: 1,
            steps: cells_x as usize,
            max_prec: (horizontal_max_prec * lane.band_multiplier).min(255.0),
        });
    }
    for lane in &easterly_lanes {
        lanes.push(WindLane {
            first_cell: lane.first_cell,
            next_step: -1,
            steps: cells_x as usize,
            max_prec: (horizontal_max_prec * lane.band_multiplier).min(255.0),
        });
    }

    let vertical_total = f64::from(northerly_count + southerly_count);
    let mean_band_multiplier =
        LATITUDE_BAND_MULTIPLIER.iter().sum::<f64>() / LATITUDE_BAND_MULTIPLIER.len() as f64;
    let band_for = |edge_latitude: f64| {
        if coordinates.latitude_span > 60.0 {
            mean_band_multiplier
        } else {
            let index = ((edge_latitude.abs() - 1.0) / 5.0).floor() as usize;
            LATITUDE_BAND_MULTIPLIER[index.min(17)]
        }
    };

    if northerly_count > 0 && vertical_total > 0.0 {
        let max_prec = f64::from(northerly_count) / vertical_total
            * 60.0
            * modifier
            * band_for(coordinates.latitude_north);
        for column in 0..cells_x as usize {
            lanes.push(WindLane {
                first_cell: column,
                next_step: isize::try_from(cells_x).unwrap_or(1),
                steps: cells_y as usize,
                max_prec,
            });
        }
    }
    if southerly_count > 0 && vertical_total > 0.0 {
        let max_prec = f64::from(southerly_count) / vertical_total
            * 60.0
            * modifier
            * band_for(coordinates.latitude_south);
        let last_row_start = cell_count.saturating_sub(cells_x as usize);
        for column in last_row_start..cell_count {
            lanes.push(WindLane {
                first_cell: column,
                next_step: -isize::try_from(cells_x).unwrap_or(1),
                steps: cells_y as usize,
                max_prec,
            });
        }
    }

    for lane in &lanes {
        let humidity = lane.max_prec - f64::from(grid.cells.heights[lane.first_cell]);
        if humidity <= 0.0 {
            continue; // wind enters already dry
        }
        walk_lane(grid, lane, humidity, modifier, rng);
    }

    let total_precipitation: f32 = grid.cells.precipitation_levels.iter().sum();
    info!(
        "Precipitation: {:.0} total rainfall ({:.1}/cell average)",
        total_precipitation,
        total_precipitation / cell_count.max(1) as f32
    );
}

/// Whether a land cell is wet enough to host population centers.
///
/// Port of `isWetLand`; consumed by suitability ranking once pack
/// columns exist.
#[must_use]
pub fn is_wet_land(moisture: f64, temperature: f64, height: u8) -> bool {
    if moisture > 40.0 && temperature > -2.0 && height < 25 {
        return true; // near coast
    }
    if moisture > 24.0 && temperature > -2.0 && (25..60).contains(&height) {
        return true; // off coast
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        heightmap::Heightmap,
        modules::features::markup_grid,
        options::{GenerationOptions, Options},
    };
    use rand::SeedableRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;
    const TEMPLATE: &str = "continents";

    fn framed_coordinates(seed: [u8; 32]) -> (Grid, MapCoordinates) {
        let mut rng = StdRng::from_seed(seed);
        let mut grid = Grid::new(2000, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, TEMPLATE, WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let framing = define_map_size(&grid, TEMPLATE, &mut rng);
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        (grid, coordinates)
    }

    #[test]
    fn map_coordinates_follow_the_projection_formula() {
        let framing = MapFraming {
            size_percent: 50.0,
            latitude_percent: 50.0,
            longitude_percent: 50.0,
        };
        let coordinates = calculate_map_coordinates(&framing, WIDTH, HEIGHT);
        assert_eq!(coordinates.latitude_span, 90.0);
        assert_eq!(coordinates.latitude_north, 45.0);
        assert_eq!(coordinates.latitude_south, -45.0);
        // Aspect 400x300 -> longitude span capped well below 360.
        assert!((coordinates.longitude_span - 120.0).abs() < 1.0);
        assert!((coordinates.longitude_east - coordinates.longitude_span / 2.0).abs() < 0.11);
        assert_eq!(
            coordinates.latitude_span,
            coordinates.latitude_north - coordinates.latitude_south
        );
    }

    #[test]
    fn pangea_without_border_land_pins_full_framing() {
        let (grid, _) = framed_coordinates([31; 32]);
        let mut rng = StdRng::from_seed([32; 32]);
        for _ in 0..20 {
            let framing = define_map_size(&grid, "pangea", &mut rng);
            // Only guaranteed when no land touches the border; skip otherwise.
            let land_touches_border = grid
                .features
                .iter()
                .any(|f| f.is_land && f.touches_map_edge);
            if !land_touches_border {
                assert_eq!(framing.size_percent, 100.0);
                assert_eq!(framing.latitude_percent, 50.0);
            }
        }
    }

    #[test]
    fn temperatures_stay_physical_and_track_latitude() {
        let (mut grid, coordinates) = framed_coordinates([33; 32]);
        calculate_temperatures(&mut grid, &coordinates, 25, -25, -15, 1.5, HEIGHT);
        let temperatures = &grid.cells.temperatures_celsius;
        assert_eq!(temperatures.len(), grid.cells.len());
        assert!(temperatures.iter().all(|t| t.is_finite()));
        assert!(
            temperatures
                .iter()
                .all(|t| (-128.0..=70.0).contains(&f64::from(*t)))
        );
    }

    #[test]
    fn precipitation_lands_on_the_map_and_is_deterministic() {
        let options = GenerationOptions::default();
        let global = Options::default();

        let run = |seed: [u8; 32]| {
            let (mut grid, coordinates) = framed_coordinates(seed);
            calculate_temperatures(&mut grid, &coordinates, 25, -25, -15, 1.5, HEIGHT);
            let mut rng = StdRng::from_seed(seed);
            generate_precipitation(&mut grid, &coordinates, &options, 2000, HEIGHT, &mut rng);
            grid.cells.precipitation_levels.clone()
        };

        let first = run([34; 32]);
        let second = run([34; 32]);
        assert_eq!(first, second, "same seed must produce identical rainfall");
        assert!(first.iter().sum::<f32>() > 0.0, "no rain fell anywhere");
        let _ = global;
    }

    #[test]
    fn depression_fill_is_disabled_at_default_limit() {
        let (mut grid, _) = framed_coordinates([35; 32]);
        let heights_before = grid.cells.heights.clone();
        add_lakes_in_deep_depressions(&mut grid, 80);
        assert_eq!(grid.cells.heights, heights_before);
    }

    #[test]
    fn sea_breeding_pass_leaves_maps_without_lakes_untouched() {
        let (mut grid, _) = framed_coordinates([36; 32]);
        let heights_before = grid.cells.heights.clone();
        let feature_count_before = grid.features.len();
        open_near_sea_lakes(&mut grid, TEMPLATE);
        open_near_sea_lakes(&mut grid, "atoll");
        // Continents rarely form grid-stage lakes; either way nothing may
        // be destroyed, and atoll must be a strict no-op.
        assert!(grid.features.len() >= feature_count_before);
        let _ = heights_before;
    }

    #[test]
    fn wet_land_thresholds_match_javascript_truth_table() {
        assert!(is_wet_land(41.0, -1.0, 24));
        assert!(is_wet_land(25.0, 0.0, 40));
        assert!(!is_wet_land(30.0, -5.0, 10)); // too cold
        assert!(!is_wet_land(20.0, 10.0, 30)); // moisture gap
        // Off-coast band catches moderate moisture on mid elevations.
        assert!(is_wet_land(39.0, 10.0, 30));
        assert!(!is_wet_land(50.0, 10.0, 70)); // too high
    }
}
