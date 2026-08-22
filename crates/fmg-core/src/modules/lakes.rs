//! Lake hydrology: closure detection, climate data, outlets.
//!
//! Port of `modules/lakes.js`. Lakes are pack features of kind
//! [`FeatureKind::Lake`]; their hydrology lives on the feature itself
//! (`flux`, `temperature`, `evaporation`, `outlet`, `closed`).
//!
//! The evaporation estimate follows the JS Penman-style formula so
//! downstream thresholds (dry/salt/freshwater groups, river outflow)
//! behave comparably; swapping in Holdridge PET is a later refinement.

use crate::graph::Grid;
use crate::modules::features::FeatureKind;
use crate::pack::Pack;

/// Vertical offset between a lake surface and its lowest shore cell.
pub const LAKE_ELEVATION_DELTA: f64 = 0.1;

/// Surface height of a lake: its lowest shore cell minus the delta.
///
/// Returns `None` when the feature has no recorded shoreline.
#[must_use]
pub fn lake_surface_height(pack: &Pack, feature_index: u32) -> Option<f64> {
    let feature = pack.features.get(feature_index)?;
    let lowest_shore = feature
        .shoreline
        .iter()
        .filter_map(|&cell| pack.cells.heights.get(cell as usize))
        .copied()
        .min()?;
    Some(f64::from(lowest_shore) - LAKE_ELEVATION_DELTA)
}

/// Convenience pass: stamp every lake's surface height onto the feature.
pub fn assign_lake_heights(pack: &mut Pack) {
    let lake_indexes: Vec<u32> = (0..pack.features.len() as u32).collect();
    for feature_index in lake_indexes {
        let kind = pack.features.get(feature_index).map(|f| f.kind);
        if kind != Some(FeatureKind::Lake) {
            continue;
        }
        let height = lake_surface_height(pack, feature_index);
        if let Some(feature) = pack.features.get_mut(feature_index) {
            feature.lake_height = height.map(|h| h as f32);
        }
    }
}

/// Flood-fill check: can a lake spill out to lower water?
///
/// Port of `detectCloseLakes`. Starting from each lake's lowest shore
/// cell, flood upward through neighbors below `MAX_ELEVATION`; reaching
/// open water marks the lake as open, otherwise it stays closed behind
/// its rim. `elevation_limit` mirrors the JS dialog default of 80.
pub fn detect_close_lakes(pack: &mut Pack, heights: &[f32], elevation_limit: u8) {
    let max_elevation_base = f64::from(elevation_limit);

    let lake_indexes: Vec<u32> = (0..pack.features.len() as u32)
        .filter(|&index| {
            pack.features
                .get(index)
                .is_some_and(|f| f.kind == FeatureKind::Lake)
        })
        .collect();

    for lake_index in lake_indexes {
        let Some(lake) = pack.features.get(lake_index) else {
            continue;
        };
        let Some(surface_height) = lake.lake_height else {
            continue;
        };
        let max_elevation =
            f64::from(surface_height) + max_elevation_base.min(99.0).min(max_elevation_base);

        // A rim above 99 units can never realistically be breached here;
        // the JS original short-circuits those as open.
        if max_elevation > 99.0 {
            if let Some(lake) = pack.features.get_mut(lake_index) {
                lake.closed = false;
            }
            continue;
        }

        let Some(lowest_shore) = lake.shoreline.iter().copied().min_by(|a, b| {
            heights
                .get(*a as usize)
                .copied()
                .unwrap_or(f32::INFINITY)
                .partial_cmp(&heights.get(*b as usize).copied().unwrap_or(f32::INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            continue;
        };

        let mut is_deep = true;
        let mut visited = vec![false; heights.len()];
        visited[lowest_shore as usize] = true;
        let mut queue = vec![lowest_shore as usize];

        while is_deep && !queue.is_empty() {
            let Some(cell_id) = queue.pop() else { break };
            let Some(neighbors) = pack.cells.neighboring_cells.get(cell_id) else {
                continue;
            };
            for &neighbor_id in neighbors {
                let neighbor = neighbor_id as usize;
                if visited[neighbor] {
                    continue;
                }
                let Some(&neighbor_height) = heights.get(neighbor) else {
                    continue;
                };
                if f64::from(neighbor_height) >= max_elevation {
                    continue;
                }
                if neighbor_height < f32::from(crate::pipeline::SEA_LEVEL) {
                    let neighbor_feature_id = pack.cells.feature_ids[neighbor];
                    let neighbor_is_ocean = pack
                        .features
                        .get(neighbor_feature_id)
                        .is_some_and(|f| f.kind == FeatureKind::Ocean);
                    let surface = f64::from(
                        pack.features
                            .get(lake_index)
                            .and_then(|f| f.lake_height)
                            .unwrap_or(f32::from(u8::MAX)),
                    );
                    let neighbor_lake_height = pack
                        .features
                        .get(neighbor_feature_id)
                        .and_then(|f| f.lake_height)
                        .unwrap_or(0.0);
                    if neighbor_is_ocean || surface > f64::from(neighbor_lake_height) {
                        is_deep = false;
                        break;
                    }
                }
                visited[neighbor] = true;
                queue.push(neighbor);
            }
        }

        if let Some(lake) = pack.features.get_mut(lake_index) {
            lake.closed = is_deep;
        }
    }
}

/// Compute per-lake hydrology: inflow, temperature, evaporation, and
/// the outlet-cell table rivers consume.
///
/// Port of `defineClimateData`. Returns a map from outlet cell index to
/// the draining lake's feature id; empty slots stay `0`.
#[must_use]
pub fn define_climate_data(
    pack: &mut Pack,
    grid: &Grid,
    heights: &[f32],
    height_exponent: f64,
) -> Vec<u32> {
    let cell_count = pack.cells.len();
    let mut lake_out_cells = vec![0_u32; cell_count];

    let annual_precipitation_for_grid_cell = |grid_cell_index: usize| -> f64 {
        crate::climate::annual_precipitation_mm(&grid.climate, grid_cell_index)
    };

    let lake_indexes: Vec<u32> = (0..pack.features.len() as u32)
        .filter(|&index| {
            pack.features
                .get(index)
                .is_some_and(|f| f.kind == FeatureKind::Lake)
        })
        .collect();

    for lake_index in lake_indexes {
        let Some(lake) = pack.features.get(lake_index) else {
            continue;
        };
        let shoreline = lake.shoreline.clone();

        // Inflow: annual precipitation falling on every shore cell.
        let flux: f64 = shoreline
            .iter()
            .filter_map(|&cell| {
                let grid_reference = *pack.cells.grid_cell_indices.get(cell as usize)? as usize;
                Some(annual_precipitation_for_grid_cell(grid_reference))
            })
            .sum();

        // Temperature: single small lakes read their first cell directly;
        // larger ones average across the shoreline.
        let temperature = if shoreline.len() < 6 {
            shoreline
                .first()
                .and_then(|&cell| {
                    let grid_ref = *pack.cells.grid_cell_indices.get(cell as usize)? as usize;
                    Some(crate::climate::annual_mean_temperature_celsius(
                        &grid.climate,
                        grid_ref,
                    ))
                })
                .unwrap_or(0.0_f32)
        } else {
            let sum: f32 = shoreline
                .iter()
                .filter_map(|&cell| {
                    let grid_ref = *pack.cells.grid_cell_indices.get(cell as usize)? as usize;
                    Some(crate::climate::annual_mean_temperature_celsius(
                        &grid.climate,
                        grid_ref,
                    ))
                })
                .sum();
            crate::utils::number_utils::round_to(f64::from(sum / shoreline.len() as f32), 1) as f32
        };

        // Penman-style open-water evaporation scaled by lake size, using
        // surface height raised through the configured exponent.
        let surface_height = f64::from(lake.lake_height.unwrap_or(20.0));
        let relief_meters = (surface_height - 18.0).powf(height_exponent);
        let raw_evaporation = ((700.0 * (f64::from(temperature) + 0.006 * relief_meters)) / 50.0
            + 75.0)
            / (80.0 - f64::from(temperature));
        let evaporation =
            crate::utils::number_utils::round_to(raw_evaporation * shoreline.len() as f64, 0)
                .max(0.0) as f32;
        let is_closed = pack.features.get(lake_index).is_some_and(|f| f.closed);
        let mut outlet_cell = None;

        if !is_closed {
            // Outlet drains through the lowest shoreline cell.
            let lowest = shoreline.iter().copied().min_by(|a, b| {
                heights
                    .get(*a as usize)
                    .copied()
                    .unwrap_or(f32::INFINITY)
                    .partial_cmp(&heights.get(*b as usize).copied().unwrap_or(f32::INFINITY))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if let Some(lowest) = lowest {
                outlet_cell = Some(lowest);
                lake_out_cells[lowest as usize] = lake_index;
            }
        }

        if let Some(feature) = pack.features.get_mut(lake_index) {
            feature.flux = flux as f32;
            feature.temperature = temperature as f32;
            feature.evaporation = evaporation as f32;
            // The draining river id is stamped later by drain_water.
            if let Some(lowest) = outlet_cell {
                let _ = lowest;
            }
        }
    }
    lake_out_cells
}

/// Drop transient river references before regeneration.
///
/// Port of `cleanupLakeData`: keeps physical identity (height, group)
/// while clearing flow bookkeeping so a fresh drain pass starts clean.
pub fn cleanup_lake_data(pack: &mut Pack) {
    for feature_index in 0..pack.features.len() as u32 {
        let Some(feature) = pack.features.get_mut(feature_index) else {
            continue;
        };
        if feature.kind != FeatureKind::Lake {
            continue;
        }
        feature.inlets.clear();
        feature.outlet = None;

        if let Some(height) = feature.lake_height {
            feature.lake_height =
                Some(crate::utils::number_utils::round_to(f64::from(height), 3) as f32);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Grid;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::modules::regraph::regraph;
    use crate::options::GenerationOptions;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn prepared_pack(seed: [u8; 32]) -> (Pack, Grid) {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(6000, &mut rng, seed, 400, 300);
        let heights = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let generation = GenerationOptions::default();
        grid.climate = crate::climate::compute_base_fields(
            &grid,
            &crate::pipeline::calculate_map_coordinates(
                &crate::pipeline::define_map_size(&grid, "continents", &mut rng),
                400,
                300,
            ),
            &crate::options::Options::default(),
            &generation.calendar,
            generation.height_exponent,
            400,
            300,
        );
        let mut pack = regraph(&grid);
        crate::modules::markup_pack::markup_pack(&mut pack, false, 400, 300);
        (pack, grid)
    }

    #[test]
    fn lake_heights_sit_below_their_lowest_shore() {
        let (mut pack, _grid) = prepared_pack([95; 32]);
        assign_lake_heights(&mut pack);
        for feature_index in 0..pack.features.len() as u32 {
            if pack
                .features
                .get(feature_index)
                .and_then(|f| f.lake_height)
                .is_none()
            {
                continue;
            }
            let feature = pack.features.get(feature_index).expect("checked");
            let lowest_shore = feature
                .shoreline
                .iter()
                .filter_map(|&c| pack.cells.heights.get(c as usize))
                .copied()
                .min()
                .expect("lakes have shorelines");
            assert!(
                f64::from(feature.lake_height.expect("set above")) < f64::from(lowest_shore),
                "lake {} surface must sit below shore",
                feature.index
            );
        }
    }

    #[test]
    fn climate_data_assigns_flux_and_evaporation() {
        let (mut pack, grid) = prepared_pack([96; 32]);
        assign_lake_heights(&mut pack);
        let working_heights: Vec<f32> = pack.cells.heights.iter().map(|&h| f32::from(h)).collect();
        detect_close_lakes(&mut pack, &working_heights, 80);
        let _lake_out_cells = define_climate_data(&mut pack, &grid, &working_heights, 1.5);

        let mut checked = 0;
        for feature in pack.features.iter() {
            if feature.kind != FeatureKind::Lake {
                continue;
            }
            assert!(feature.flux.is_finite());
            assert!(feature.evaporation >= 0.0, "negative evaporation");
            assert!(feature.temperature > -80.0 && feature.temperature < 80.0);
            // Closed lakes never have outlets.
            if feature.closed {
                assert!(feature.outlet.is_none());
            }
            checked += 1;
        }
        assert!(checked > 0 || pack.features.len() < 5);
    }
}
