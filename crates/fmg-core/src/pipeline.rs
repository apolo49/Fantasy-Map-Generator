//! Pipeline glue ported from `main.js`.
//!
//! These steps sit between the heightmap and the pack: lake carving on
//! the grid, climate fields (temperature, precipitation), and the
//! geographic frame (map size, globe coordinates) that later passes
//! reference.

use log::info;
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
        (self.latitude_north - (y / graph_height) * self.latitude_span).clamp(-90.0, 90.0)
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
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;

    fn framed_grid(seed: [u8; 32], template: &str) -> Grid {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(2000, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, template, WIDTH, HEIGHT, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        grid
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
        // Aspect 4:3 -> span capped far below 360 degrees.
        assert!((coordinates.longitude_span - 120.0).abs() < 1.0);
        assert_eq!(
            coordinates.latitude_span,
            coordinates.latitude_north - coordinates.latitude_south
        );
    }

    #[test]
    fn depression_fill_is_disabled_at_default_limit() {
        let mut grid = framed_grid([35; 32], "continents");
        let heights_before = grid.cells.heights.clone();
        add_lakes_in_deep_depressions(&mut grid, 80);
        assert_eq!(grid.cells.heights, heights_before);
    }

    #[test]
    fn atoll_template_skips_the_sea_breaching_pass() {
        let mut grid = framed_grid([36; 32], "continents");
        let snapshot_heights = grid.cells.heights.clone();
        let snapshot_features = grid.features.len();
        open_near_sea_lakes(&mut grid, "atoll");
        assert_eq!(grid.cells.heights, snapshot_heights);
        assert_eq!(grid.features.len(), snapshot_features);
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
