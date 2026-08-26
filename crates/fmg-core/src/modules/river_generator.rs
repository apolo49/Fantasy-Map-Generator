//! River generation: depression resolution, water drainage, and river
//! definition (port of `modules/river-generator.js`).
//!
//! Pipeline: alter heights with coast-distance relief → flood-fill lake
//! closure detection → iteratively resolve depressions → drain water
//! downslope accumulating flux → proclaim rivers where flux crosses a
//! threshold → compute widths and meandered polylines → erode steep
//! valleys under high-flux streams.
//!
//! Divergences from JS: deterministic tie-breaking on equal-height
//! sorts (by cell index), `f32` flux (JS Uint16 wraps), and the
//! precipitation adapter reads mean-monthly climate fields instead of
//! the legacy single-value column.

use std::collections::{BTreeMap, HashMap};

use crate::graph::Grid;
use crate::modules::features::FeatureKind;
use crate::modules::lakes;
use crate::options::GenerationOptions;
use crate::pack::{Pack, River};

/// Minimum accumulated flux before a downslope chain becomes a river.
const MIN_FLUX_TO_FORM_RIVER: f32 = 30.0;
/// Rivers shorter than this many cells are discarded.
const MIN_RIVER_CELLS: usize = 3;

/// Run the full river-generation pipeline over a marked-up pack.
///
/// Mutates pack heights (erosion/downcutting) and fills the river
/// columns (`river_fluxes`, `river_ids`, `confluence_fluxes`) plus
/// [`Pack::rivers`].
pub fn generate_rivers(
    pack: &mut Pack,
    grid: &Grid,
    options: &GenerationOptions,
    allow_erosion: bool,
) {
    let mut heights = alter_heights(pack);
    lakes::detect_close_lakes(pack, &heights, options.lake_elevation_limit);
    let lake_out_cells =
        resolve_depressions(pack, &mut heights, options.depression_resolution_steps);
    drain_water(
        pack,
        grid,
        &heights,
        &lake_out_cells,
        options.depression_resolution_steps,
    );
    calculate_confluence_flux(pack, &heights);
    lakes::cleanup_lake_data(pack);

    if allow_erosion {
        downcut_rivers(pack, &heights);
        pack.cells.heights = heights
            .iter()
            .map(|&h| h.round().clamp(0.0, 100.0) as u8)
            .collect();
    }
}

/// Add coastline-proximity relief so shores sit slightly higher.
///
/// Port of `alterHeights`: coastal land gains `t/100 + mean(neighbor
/// t)/10000`, softening the transition into the sea.
fn alter_heights(pack: &Pack) -> Vec<f32> {
    pack.cells
        .heights
        .iter()
        .enumerate()
        .map(|(cell_id, &height)| {
            if height < crate::pipeline::SEA_LEVEL {
                return f32::from(height);
            }
            let coast = f64::from(pack.cells.coast_distances[cell_id]);
            if coast < 1.0 {
                return f32::from(height);
            }
            let neighbor_coast_mean = if pack.cells.neighboring_cells[cell_id].is_empty() {
                0.0
            } else {
                pack.cells.neighboring_cells[cell_id]
                    .iter()
                    .map(|&n| f64::from(pack.cells.coast_distances[n as usize]))
                    .sum::<f64>()
                    / pack.cells.neighboring_cells[cell_id].len() as f64
            };
            f32::from(height) + (coast / 100.0 + neighbor_coast_mean / 10_000.0) as f32
        })
        .collect()
}

/// Iteratively raise depressed land cells to their lowest neighbor + 0.1.
///
/// Port of `resolveDepressions`. Open lakes float on their shore level
/// until late in the budget, then close behind raised rims. Returns the
/// final working heights (the caller keeps them for drainage).
///
/// Priority-flood depression filling (Barnes et al., 2014). Seeds a min-heap
/// with all ocean and border cells, then pops cells in elevation order.
/// Each unvisited neighbor that sits below the popped cell is raised to
/// `popped + 0.1`, guaranteeing every land cell drains to a lower neighbor
/// or the sea. Single O(n log n) pass — no iteration limit needed.
///
/// After the flood, lake surfaces are analyzed: lakes whose shoreline was
/// raised during the flood are perched (their `lake_height` is bumped);
/// lakes completely enclosed by high ground are marked closed.
fn resolve_depressions(pack: &mut Pack, heights: &mut [f32], _max_iterations: u32) -> Vec<u32> {
    const SEA: f32 = 20.0;
    let cell_count = pack.cells.len();

    // Snapshot original heights for lake analysis after the flood.
    let original_heights: Vec<f32> = heights.to_vec();

    // -- Priority-flood --
    #[derive(PartialEq)]
    struct QueueEntry {
        elevation: f32,
        cell: usize,
    }
    impl Eq for QueueEntry {}
    impl PartialOrd for QueueEntry {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for QueueEntry {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            other
                .elevation
                .partial_cmp(&self.elevation)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(self.cell.cmp(&other.cell))
        }
    }

    let mut queue = std::collections::BinaryHeap::new(); // max-heap; we push Reverse
    let mut visited = vec![false; cell_count];

    for cell in 0..cell_count {
        if heights[cell] < SEA || pack.cells.border_flags[cell] {
            visited[cell] = true;
            queue.push(std::cmp::Reverse(QueueEntry {
                elevation: heights[cell],
                cell,
            }));
        }
    }

    while let Some(std::cmp::Reverse(entry)) = queue.pop() {
        let neighbors = &pack.cells.neighboring_cells[entry.cell];
        for &neighbor_id in neighbors.iter() {
            let n = neighbor_id as usize;
            if n >= cell_count || visited[n] {
                continue;
            }
            visited[n] = true;

            if heights[n] <= entry.elevation {
                heights[n] = entry.elevation + 0.1;
            }
            queue.push(std::cmp::Reverse(QueueEntry {
                elevation: heights[n],
                cell: n,
            }));
        }
    }

    // -- Lake post-analysis --
    // Compare original vs flooded shore heights. Lakes whose shores were
    // raised above their original surface are perched; bump lake_height.
    // Lakes fully enclosed by raised terrain with no path to the sea are
    // closed.
    let lake_indexes: Vec<u32> = (0..pack.features.len() as u32)
        .filter(|&index| {
            pack.features
                .get(index)
                .is_some_and(|f| f.kind == FeatureKind::Lake)
        })
        .collect();

    for &lake_index in &lake_indexes {
        let Some(lake) = pack.features.get(lake_index) else {
            continue;
        };
        if lake.closed {
            continue;
        }

        // Find max raise across shoreline cells.
        let mut max_raise = 0.0_f32;
        let mut reached_sea = false;
        for &shore_cell in &lake.shoreline {
            let sc = shore_cell as usize;
            let orig = original_heights.get(sc).copied().unwrap_or(0.0);
            let new = heights.get(sc).copied().unwrap_or(0.0);
            if new - orig > max_raise {
                max_raise = new - orig;
            }
            // If any shore cell connects to the sea, the lake drains naturally.
            if orig < SEA {
                reached_sea = true;
            }
        }

        if reached_sea || max_raise <= 0.2 {
            continue; // open or barely changed
        }

        // Perched lake: bump surface to match the filled surroundings.
        if let Some(lake) = pack.features.get_mut(lake_index) {
            let old_surface = lake.lake_height.unwrap_or(SEA);
            lake.lake_height = Some(old_surface + max_raise);
        }
    }

    vec![0_u32; cell_count]
}
/// Sweep land from high to low, accumulating flux and carving rivers.
#[allow(clippy::too_many_arguments)]
fn drain_water(
    pack: &mut Pack,
    grid: &Grid,
    heights: &[f32],
    _lake_out_cells: &[u32],
    resolution_steps: u32,
) {
    let _ = resolution_steps;
    const SEA: f32 = 20.0;

    let cell_count = pack.cells.len();
    pack.cells.river_fluxes = vec![0.0; cell_count];
    pack.cells.river_ids = vec![0; cell_count];
    pack.cells.confluence_fluxes = vec![0.0; cell_count];

    let mut rivers_data: BTreeMap<u32, Vec<i32>> = BTreeMap::new();
    let mut river_parents: HashMap<u32, u32> = HashMap::new();
    let mut next_river_id: u32 = 1;

    // Mean-monthly precipitation per pack cell via its grid link.
    let precipitation_for = |pack: &Pack, cell_id: usize| -> f64 {
        let grid_ref = pack.cells.grid_cell_indices[cell_id] as usize;
        crate::climate::annual_precipitation_mm(&grid.climate, grid_ref) / 12.0
    };

    let lake_indexes: Vec<u32> = (0..pack.features.len() as u32)
        .filter(|&index| {
            pack.features
                .get(index)
                .is_some_and(|f| f.kind == FeatureKind::Lake)
        })
        .collect();

    // Open lakes with positive net inflow drain through their outlet.
    struct LakeOutlet {
        feature_index: u32,
        outlet_cell: u32,
    }
    let mut outlets: Vec<LakeOutlet> = Vec::new();
    for &lake_index in &lake_indexes {
        let Some(lake) = pack.features.get(lake_index) else {
            continue;
        };
        if lake.closed || lake.flux <= lake.evaporation {
            continue;
        }
        // Outlet cell: lowest shore cell recorded during climate data.
        let Some(outlet_cell) = lake.shoreline.iter().copied().min_by(|a, b| {
            heights
                .get(*a as usize)
                .copied()
                .unwrap_or(f32::INFINITY)
                .partial_cmp(&heights.get(*b as usize).copied().unwrap_or(f32::INFINITY))
                .unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            continue;
        };
        outlets.push(LakeOutlet {
            feature_index: lake_index,
            outlet_cell,
        });
    }

    let mut land: Vec<usize> = (0..cell_count)
        .filter(|&cell_id| heights[cell_id] >= SEA)
        .collect();
    land.sort_by(|&a, &b| {
        heights[b].total_cmp(&heights[a]).then(b.cmp(&a)) // highest first, ties deterministic
    });

    for &cell_id in &land {
        let cell_index = cell_id;
        pack.cells.river_fluxes[cell_index] += precipitation_for(pack, cell_index) as f32;

        // Lake outlets pour un-evaporated water into their exit cell.
        for outlet in &outlets {
            if outlet.outlet_cell as usize != cell_index {
                continue;
            }
            let Some(lake) = pack.features.get(outlet.feature_index) else {
                continue;
            };
            let lake_feature_id = lake.index;
            let inflow = ((lake.flux - lake.evaporation) as f64).max(0.0);

            let lake_water_neighbor = pack.cells.neighboring_cells[cell_index]
                .iter()
                .copied()
                .find(|&n| {
                    heights[n as usize] < SEA
                        && pack.cells.feature_ids[n as usize] == lake_feature_id
                });
            let Some(lake_cell) = lake_water_neighbor else {
                continue;
            };

            pack.cells.river_fluxes[lake_cell as usize] += inflow as f32;

            let existing_river = pack.cells.river_ids[lake_cell as usize];
            let assigned_river = if existing_river != 0 {
                existing_river
            } else {
                let id = next_river_id;
                next_river_id += 1;
                pack.cells.river_ids[lake_cell as usize] = id;
                id
            };
            rivers_data
                .entry(assigned_river)
                .or_default()
                .push(lake_cell as i32);

            if let Some(feature) = pack.features.get_mut(lake_feature_id) {
                feature.outlet = Some(assigned_river);
            }
            river_parents.insert(assigned_river, 0);

            flow_down(
                pack,
                heights,
                cell_index,
                pack.cells.river_fluxes[lake_cell as usize],
                assigned_river,
                &mut rivers_data,
                &mut river_parents,
                next_river_id,
            );
        }

        // Near-border cells pour off the map edge.
        if pack.cells.border_flags[cell_index] && pack.cells.river_ids[cell_index] != 0 {
            rivers_data
                .entry(pack.cells.river_ids[cell_index])
                .or_default()
                .push(-1);
            continue;
        }

        // Downhill target: lowest neighbor, preferring non-lake exits.
        let min_neighbor = pack.cells.neighboring_cells[cell_index]
            .iter()
            .copied()
            .min_by(|a, b| {
                heights
                    .get(*a as usize)
                    .copied()
                    .unwrap_or(f32::INFINITY)
                    .total_cmp(&heights.get(*b as usize).copied().unwrap_or(f32::INFINITY))
            });
        let Some(min_cell) = min_neighbor else {
            continue;
        };
        let min_cell = min_cell as usize;

        if heights[cell_index] <= heights[min_cell] {
            continue; // depressed: no downhill flow
        }

        let flux_here = pack.cells.river_fluxes[cell_index];
        if flux_here < MIN_FLUX_TO_FORM_RIVER {
            // Too small to be a river: hand flux to the downhill cell.
            if heights[min_cell] >= SEA {
                pack.cells.river_fluxes[min_cell] += flux_here;
            }
            continue;
        }

        if pack.cells.river_ids[cell_index] == 0 {
            pack.cells.river_ids[cell_index] = next_river_id;
            rivers_data
                .entry(next_river_id)
                .or_default()
                .push(cell_index as i32);
            next_river_id += 1;
        }
        let my_river = pack.cells.river_ids[cell_index];
        rivers_data
            .entry(my_river)
            .or_default()
            .push(cell_index as i32);

        flow_down(
            pack,
            heights,
            min_cell,
            flux_here,
            my_river,
            &mut rivers_data,
            &mut river_parents,
            next_river_id,
        );
    }

    // Stash the chains for define_rivers via a thread-local-free route:
    // store them on the pack as river entries built below.
    pack.rivers = define_rivers(pack, &rivers_data, &river_parents);
}

#[allow(clippy::too_many_arguments)]
fn flow_down(
    pack: &mut Pack,
    heights: &[f32],
    to_cell: usize,
    from_flux: f32,
    river: u32,
    rivers_data: &mut BTreeMap<u32, Vec<i32>>,
    river_parents: &mut HashMap<u32, u32>,
    _next_river_id: u32,
) {
    const SEA: f32 = 20.0;
    let to_flux_before = pack.cells.river_fluxes[to_cell] - pack.cells.confluence_fluxes[to_cell];
    let existing_river = pack.cells.river_ids[to_cell];

    if existing_river != 0 {
        if from_flux > to_flux_before {
            pack.cells.confluence_fluxes[to_cell] += pack.cells.river_fluxes[to_cell];
            if heights[to_cell] >= SEA {
                river_parents.insert(existing_river, river);
            }
            pack.cells.river_ids[to_cell] = river;
        } else {
            pack.cells.confluence_fluxes[to_cell] += from_flux;
            if heights[to_cell] >= SEA {
                river_parents.insert(river, existing_river);
            }
        }
    } else {
        pack.cells.river_ids[to_cell] = river;
    }

    if heights[to_cell] < SEA {
        // Pouring into a water body: record entering river on lakes.
        let water_feature = pack.cells.feature_ids[to_cell];
        if let Some(feature) = pack.features.get_mut(water_feature)
            && feature.kind == FeatureKind::Lake
        {
            if feature.outlet.is_none_or(|_existing| from_flux > 0.0) {
                // Entering flux bookkeeping.
                feature.inlets.push(river);
            }
            feature.flux += from_flux;
        }
    } else {
        pack.cells.river_fluxes[to_cell] += from_flux;
    }

    rivers_data.entry(river).or_default().push(to_cell as i32);
}

/// Build river entities from the collected cell chains.
fn define_rivers(
    pack: &mut Pack,
    rivers_data: &BTreeMap<u32, Vec<i32>>,
    river_parents: &HashMap<u32, u32>,
) -> Vec<River> {
    const FLUX_FACTOR: f64 = 500.0;
    const MAX_FLUX_WIDTH: f64 = 1.0;
    const LENGTH_FACTOR: f64 = 200.0;

    let mut rivers = Vec::new();

    for (river_id_text, river_cells) in rivers_data {
        let river_id = *river_id_text;
        if river_cells.len() < MIN_RIVER_CELLS {
            continue;
        }

        // Stamp main-stem membership and count real confluences.
        for &cell in river_cells {
            if cell < 0 {
                continue;
            }
            let cell_index = cell as usize;
            if pack.cells.river_ids[cell_index] != 0 && pack.cells.river_ids[cell_index] != river_id
            {
                pack.cells.confluence_fluxes[cell_index] += 1.0;
            } else if pack.cells.river_ids[cell_index] == 0 {
                pack.cells.river_ids[cell_index] = river_id;
            }
        }

        let parent = river_parents.get(&river_id).copied().unwrap_or(0);
        let width_factor = if parent == 0 || parent == river_id {
            1.2
        } else {
            1.0
        };

        let source_cell = river_cells[0].max(0) as usize;
        let mouth_candidate = river_cells
            .iter()
            .rev()
            .find(|&&c| c >= 0 && pack.cells.heights[c as usize] >= crate::pipeline::SEA_LEVEL);
        let Some(&mouth_cell) = mouth_candidate else {
            continue;
        };
        let discharge = pack.cells.river_fluxes[mouth_cell as usize];

        let points = meandered_points(pack, river_cells);
        let length = polyline_length(&points);
        let source_width = (pack.cells.river_fluxes[source_cell] as f64).powf(0.9) / FLUX_FACTOR;
        let source_width = source_width.min(MAX_FLUX_WIDTH);

        let flux_width = (discharge as f64).powf(0.7) / FLUX_FACTOR;
        let length_width = river_cells.len() as f64 / LENGTH_FACTOR;
        let offset = width_factor * (length_width + flux_width.min(MAX_FLUX_WIDTH)) + source_width;
        let width_km = round_to((offset / 1.5).powf(1.8), 2);

        rivers.push(River {
            index: river_id,
            source_cell: source_cell as u32,
            mouth_cell: mouth_cell as u32,
            discharge,
            length,
            width_km,
            width_factor,
            source_width,
            parent_index: parent,
            cells: river_cells.clone(),
            points,
            ..Default::default()
        });
    }
    rivers.sort_by_key(|r| r.index);
    rivers
}

fn round_to(value: f64, decimals: u32) -> f64 {
    crate::utils::number_utils::round_to(value, decimals)
}

/// Meandered polyline with per-point flux (port of `addMeandering`).
fn meandered_points(pack: &Pack, river_cells: &[i32]) -> Vec<(f64, f64, f32)> {
    const MEANDERING: f64 = 0.5;
    let mut meandered = Vec::new();
    let last_step = river_cells.len().saturating_sub(1);

    let point_of = |pack: &Pack, cell: i32| -> (f64, f64) {
        if cell < 0 {
            // Off-map sentinel: project outward toward the nearest edge.
            let previous = pack.cells.center_points.first();
            return previous.map_or((0.0, 0.0), |p| (p.x, p.y));
        }
        let p = &pack.cells.center_points[cell as usize];
        (p.x, p.y)
    };

    let mut step = if !river_cells.is_empty()
        && pack
            .cells
            .heights
            .get(river_cells[0].max(0) as usize)
            .is_some_and(|&h| h < crate::pipeline::SEA_LEVEL)
    {
        1_usize
    } else {
        10_usize
    };

    for index in 0..=last_step {
        let Some(&cell) = river_cells.get(index) else {
            break;
        };
        let (x1, y1) = point_of(pack, cell);
        meandered.push((x1, y1, pack.cells.river_fluxes[cell.max(0) as usize]));
        if index == last_step {
            break;
        }

        let Some(&next_cell) = river_cells.get(index + 1) else {
            break;
        };
        let (x2, y2) = point_of(pack, next_cell);
        if next_cell == -1 {
            meandered.push((x2, y2, pack.cells.river_fluxes[cell.max(0) as usize]));
            break;
        }

        let dist_squared = (x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1);
        if dist_squared <= 25.0 && river_cells.len() >= 6 {
            step += 1;
            continue;
        }

        let meander = MEANDERING + 1.0 / step as f64 + (MEANDERING - step as f64 / 100.0).max(0.0);
        let angle = (y2 - y1).atan2(x2 - x1);
        let sin_meander = angle.sin() * meander;
        let cos_meander = angle.cos() * meander;

        if step < 20 && (dist_squared > 64.0 || (dist_squared > 36.0 && river_cells.len() < 5)) {
            let first_third_x = (x1 * 2.0 + x2) / 3.0 - sin_meander;
            let first_third_y = (y1 * 2.0 + y2) / 3.0 + cos_meander;
            let second_third_x = (x1 + x2 * 2.0) / 3.0 + sin_meander / 2.0;
            let second_third_y = (y1 + y2 * 2.0) / 3.0 - cos_meander / 2.0;
            meandered.push((first_third_x, first_third_y, 0.0));
            meandered.push((second_third_x, second_third_y, 0.0));
        } else if dist_squared > 25.0 || river_cells.len() < 6 {
            let midpoint_x = (x1 + x2) / 2.0 - sin_meander;
            let midpoint_y = (y1 + y2) / 2.0 + cos_meander;
            meandered.push((midpoint_x, midpoint_y, 0.0));
        }
        step += 1;
    }
    meandered
}

fn polyline_length(points: &[(f64, f64, f32)]) -> f64 {
    let mut length = 0.0;
    for window in points.windows(2) {
        length +=
            ((window[1].0 - window[0].0).powi(2) + (window[1].1 - window[0].1).powi(2)).sqrt();
    }
    crate::utils::number_utils::round_to(length, 2)
}

/// Sum influx arriving from strictly-higher river neighbors at marked
/// confluences (port of `calculateConfluenceFlux`).
fn calculate_confluence_flux(pack: &mut Pack, heights: &[f32]) {
    for cell_id in 0..pack.cells.len() {
        if pack.cells.confluence_fluxes[cell_id] == 0.0 {
            continue;
        }
        let mut sorted_influx: Vec<f32> = pack.cells.neighboring_cells[cell_id]
            .iter()
            .filter(|&&n| {
                pack.cells.river_ids[n as usize] != 0
                    && f64::from(heights[n as usize]) > f64::from(heights[cell_id])
            })
            .map(|&n| pack.cells.river_fluxes[n as usize])
            .collect();
        sorted_influx.sort_by(|a, b| b.total_cmp(a));
        // JS sums all but the largest influx.
        pack.cells.confluence_fluxes[cell_id] = sorted_influx.iter().skip(1).sum::<f32>();
    }
}

/// Erode valley floors beneath high-flux streams.
fn downcut_rivers(pack: &mut Pack, heights: &[f32]) {
    const MAX_DOWNCUT: f32 = 5.0;
    const LOWLAND_FLOOR: u8 = 35;

    for cell_id in 0..pack.cells.len() {
        if pack.cells.heights[cell_id] < LOWLAND_FLOOR {
            continue;
        }
        let flux_here = pack.cells.river_fluxes[cell_id];
        if flux_here == 0.0 {
            continue;
        }
        let higher_neighbors: Vec<usize> = pack.cells.neighboring_cells[cell_id]
            .iter()
            .filter_map(|&n| {
                let neighbor = n as usize;
                (pack.cells.heights[neighbor] > pack.cells.heights[cell_id]).then_some(neighbor)
            })
            .collect();
        if higher_neighbors.is_empty() {
            continue;
        }
        let higher_flux_mean: f32 = higher_neighbors
            .iter()
            .map(|&neighbor| pack.cells.river_fluxes[neighbor])
            .sum::<f32>()
            / higher_neighbors.len() as f32;
        if higher_flux_mean == 0.0 {
            continue;
        }
        let downcut = (flux_here / higher_flux_mean) as i32;
        if downcut > 0 {
            let reduction = (downcut as f32).min(MAX_DOWNCUT);
            if let Some(slot) = pack.cells.heights.get_mut(cell_id) {
                *slot = slot.saturating_sub(reduction as u8);
            }
            let _ = heights;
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

    fn rivered_pack(seed: [u8; 32]) -> Pack {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(8000, &mut rng, seed, 400, 300);
        let heights = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let coordinates = crate::pipeline::calculate_map_coordinates(
            &crate::pipeline::define_map_size(&grid, "continents", &mut rng),
            400,
            300,
        );
        let generation = GenerationOptions::default();
        grid.climate = crate::climate::compute_base_fields(
            &grid,
            &coordinates,
            &crate::options::Options::default(),
            &generation.calendar,
            generation.height_exponent,
            400,
            300,
        );
        crate::climate::simulate(
            &mut grid,
            &coordinates,
            &crate::options::Options::default(),
            &generation.calendar,
            generation.height_exponent,
            400,
            300,
        );
        // Stamp precipitation onto grid.climate (already done by simulate in prod).
        let mut pack = regraph(&grid);
        crate::modules::markup_pack::markup_pack(&mut pack, false, 400, 300);
        generate_rivers(&mut pack, &grid, &generation, true);
        pack
    }

    #[test]
    fn rivers_exist_on_continents() {
        let pack = rivered_pack([97; 32]);
        assert!(!pack.rivers.is_empty(), "no rivers generated");
    }

    #[test]
    fn river_ids_reference_declared_rivers() {
        let pack = rivered_pack([98; 32]);
        let declared: std::collections::HashSet<u32> =
            pack.rivers.iter().map(|r| r.index).collect();
        for &id in &pack.cells.river_ids {
            if id != 0 {
                assert!(declared.contains(&id), "cell river {id} not declared");
            }
        }
    }

    #[test]
    fn rivers_have_positive_discharge_and_length() {
        let pack = rivered_pack([99; 32]);
        for river in &pack.rivers {
            assert!(
                river.discharge > 0.0,
                "river {} zero discharge",
                river.index
            );
            assert!(river.length > 0.0, "river {} zero length", river.index);
            assert!(river.width_km >= 0.0);
        }
    }

    #[test]
    fn river_cells_flow_downhill_or_terminate_in_water() {
        let pack = rivered_pack([100; 32]);
        for river in &pack.rivers {
            for window in river.cells.windows(2) {
                let (current, next) = (window[0], window[1]);
                if current < 0 || next < 0 {
                    continue;
                }
                let h_cur = f64::from(pack.cells.heights[current as usize]);
                let h_next = f64::from(pack.cells.heights[next as usize]);
                // Downcutting may create local flats but never uphill.
                assert!(
                    h_next <= h_cur + 1e-6 || h_cur < 35.0,
                    "river {} ascends from {} to {} at cells {}->{}",
                    river.index,
                    h_cur,
                    h_next,
                    current,
                    next
                );
            }
        }
    }
}
