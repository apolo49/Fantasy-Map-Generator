//! Pack-stage feature markup, harbor/haven assignment, and grouping.
//!
//! Port of `Features.markupPack` and `specify` from
//! `modules/features.js`. Discovery mirrors `markup_grid` but runs on
//! the densified pack graph, additionally assigning coastal haven and
//! harbor columns plus full feature outlines with clipped areas.
//!
//! Group assignment lives in [`specify_groups`] and expects lake
//! hydrology (flux, evaporation) to already exist — on the JavaScript
//! side `specify` also runs after `Rivers.generate`.

use std::collections::VecDeque;

use delaunator::Point;

use crate::modules::features::{
    DEEP_WATER, DEEPER_LAND, FeatureGroup, FeatureKind, LAND_COAST, LANDLOCKED, UNMARKED,
    WATER_COAST, clip_poly, connect_vertices, polygon_area,
};
use crate::pack::Pack;

/// Sea level used by every pack-stage pass.
pub const SEA_LEVEL_PACK: u8 = 20;

/// Run pack-stage feature discovery.
///
/// Fills coastline-distance field, feature ids, harbor/haven columns,
/// feature outlines, areas, and lake shorelines. Group assignment and
/// naming happen later in [`specify_groups`].
pub fn markup_pack(pack: &mut Pack, wrap_x: bool, graph_width: u32, graph_height: u32) {
    let cell_count = pack.cells.len();
    if cell_count == 0 {
        return;
    }

    let mut coast_distances = vec![UNMARKED; cell_count];
    let mut feature_ids = vec![0_u32; cell_count];
    let mut haven_cells = vec![0_u32; cell_count];
    let mut water_neighbor_counts = vec![0_u8; cell_count];
    let heights = pack.cells.heights.clone();

    let mut features = crate::modules::features::FeatureCollection::new();

    // Components are discovered by scanning for the next unmarked cell;
    // the search cursor never needs to rewind since earlier cells are
    // all marked by construction.
    let mut search_from = 0_usize;
    while let Some(offset) = feature_ids[search_from..].iter().position(|&id| id == 0) {
        let first_cell = search_from + offset;
        let feature_index = features.len() as u32;
        feature_ids[first_cell] = feature_index;

        let first_is_land = heights[first_cell] >= SEA_LEVEL_PACK;
        let mut touches_map_edge = false;
        let mut member_count = 1_u32;

        let mut queue = VecDeque::from([first_cell as u32]);
        while let Some(cell_id) = queue.pop_back() {
            let cell = cell_id as usize;
            if pack.cells.border_flags[cell] {
                touches_map_edge = true;
            }

            for &neighbor_id in &pack.cells.neighboring_cells[cell] {
                let neighbor = neighbor_id as usize;
                let neighbor_is_land = heights[neighbor] >= SEA_LEVEL_PACK;

                if first_is_land && !neighbor_is_land {
                    coast_distances[cell] = LAND_COAST;
                    coast_distances[neighbor] = WATER_COAST;
                } else if first_is_land && neighbor_is_land {
                    if coast_distances[neighbor] == UNMARKED && coast_distances[cell] == LAND_COAST
                    {
                        coast_distances[neighbor] = LANDLOCKED;
                    } else if coast_distances[cell] == UNMARKED
                        && coast_distances[neighbor] == LAND_COAST
                    {
                        coast_distances[cell] = LANDLOCKED;
                    }
                }

                if first_is_land == neighbor_is_land && feature_ids[neighbor] == 0 {
                    feature_ids[neighbor] = feature_index;
                    queue.push_back(neighbor_id);
                    member_count += 1;
                }
            }
        }

        features.register(
            crate::modules::features::FeatureKind::from_markup(first_is_land, touches_map_edge),
            first_is_land,
            touches_map_edge,
        );
        if let Some(feature) = features.get_mut(feature_index) {
            feature.cell_count = member_count;
            feature.first_cell = first_cell as u32;
        }
        search_from = first_cell;
    }

    assign_harbors_and_havens(
        &pack.cells.neighboring_cells,
        &heights,
        &pack.cells.center_points,
        wrap_x,
        graph_width,
        &mut haven_cells,
        &mut water_neighbor_counts,
    );

    expand_deep_fields(&mut coast_distances, &pack.cells.neighboring_cells);

    build_feature_outlines(pack, &feature_ids, graph_width, graph_height, &mut features);

    pack.cells.coast_distances = coast_distances;
    pack.cells.feature_ids = feature_ids;
    pack.cells.haven_cells = haven_cells;
    pack.cells.water_neighbor_counts = water_neighbor_counts;
    pack.features = features;
}

/// For every land cell adjacent to water: record the closest water
/// neighbor (haven) and how many water neighbors exist (harbor).
fn assign_harbors_and_havens(
    neighboring_cells: &[Vec<u32>],
    heights: &[u8],
    center_points: &[Point],
    wrap_x: bool,
    graph_width: u32,
    haven_cells: &mut [u32],
    water_neighbor_counts: &mut [u8],
) {
    let squared_distance = |a: &Point, b: &Point| {
        let raw_dx = (a.x - b.x).abs();
        let dx = if wrap_x {
            raw_dx.min(f64::from(graph_width) - raw_dx)
        } else {
            raw_dx
        };
        dx * dx + (a.y - b.y) * (a.y - b.y)
    };
    for cell_id in 0..neighboring_cells.len() {
        if heights[cell_id] < SEA_LEVEL_PACK {
            continue;
        }
        let water_neighbors: Vec<u32> = neighboring_cells[cell_id]
            .iter()
            .copied()
            .filter(|&n| heights[n as usize] < SEA_LEVEL_PACK)
            .collect();
        if water_neighbors.is_empty() {
            continue;
        }
        water_neighbor_counts[cell_id] = water_neighbors.len() as u8;
        let cell_point = center_points[cell_id].clone();
        let closest = water_neighbors
            .iter()
            .copied()
            .min_by(|&a, &b| {
                squared_distance(&cell_point, &center_points[a as usize])
                    .partial_cmp(&squared_distance(&cell_point, &center_points[b as usize]))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("non-empty above");
        haven_cells[cell_id] = closest;
    }
}

/// Deep-water rings into oceans plus deeper-land rings inland — the
/// pack stage marks both directions, unlike the grid stage.
fn expand_deep_fields(field: &mut [i8], neighboring_cells: &[Vec<u32>]) {
    crate::modules::features::expand_distance_field(
        field,
        neighboring_cells,
        DEEPER_LAND,
        1,
        i8::MAX,
    );
    crate::modules::features::expand_distance_field(field, neighboring_cells, DEEP_WATER, -1, -10);
}

/// Walk each non-ocean feature's outline, compute its clipped area,
/// and collect lake shorelines (port of JS `addFeature`).
fn build_feature_outlines(
    pack: &Pack,
    feature_ids: &[u32],
    graph_width: u32,
    graph_height: u32,
    features: &mut crate::modules::features::FeatureCollection,
) {
    let cell_count = pack.cells.len();

    for feature_index in 1..features.len() as u32 {
        let kind = match features.get(feature_index) {
            Some(feature) if feature.kind != FeatureKind::Ocean => feature.kind,
            _ => continue, // oceans have no outline; area stays zero
        };

        let of_feature = |cell_id: usize| {
            feature_ids
                .get(cell_id)
                .is_some_and(|&f| f == feature_index)
        };
        let of_different = |cell_id: usize| !of_feature(cell_id);

        // Find any member cell touching the map edge or a foreign cell.
        let start_cell = (0..cell_count).find(|&c| {
            of_feature(c)
                && (pack.cells.border_flags[c]
                    || pack.cells.neighboring_cells[c]
                        .iter()
                        .any(|&n| of_different(n as usize)))
        });
        let Some(start_cell) = start_cell else {
            continue;
        };

        let starting_vertex =
            pack.cells.corner_vertices[start_cell]
                .iter()
                .copied()
                .find(|&vertex| {
                    pack.vertices
                        .member_cells
                        .get(vertex as usize)
                        .is_some_and(|members| {
                            members.iter().any(|&c| of_feature(c as usize))
                                && members.iter().any(|&c| of_different(c as usize))
                        })
                });
        let Some(starting_vertex) = starting_vertex else {
            continue;
        };

        let outline = connect_vertices(&pack.vertices, starting_vertex as usize, &of_feature);

        if outline.len() < 3 {
            log::warn!(
                "feature {feature_index} ({kind:?}): outline has {} vertices, starting_vertex={starting_vertex}, start_cell={start_cell}",
                outline.len()
            );
        }

        if outline.len() >= 3 {
            // Verify consecutive vertices are adjacent in the Voronoi graph.
            for pair in outline.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                debug_assert!(
                    pack.vertices.neighboring_vertices[a].contains(&(b as u32))
                        || pack.vertices.neighboring_vertices[b].contains(&(a as u32)),
                    "feature {feature_index}: vertices {a} and {b} are not adjacent"
                );
            }
        }

        let polygon: Vec<Point> = outline
            .iter()
            .filter_map(|&vertex| pack.vertices.coordinates.get(vertex).cloned())
            .collect();
        let clipped_polygon =
            clip_poly(&polygon, (f64::from(graph_width), f64::from(graph_height)));
        let area = polygon_area(&clipped_polygon).abs();

        let shoreline: Vec<u32> = outline
            .iter()
            .filter_map(|vertex| pack.vertices.member_cells.get(*vertex))
            .flatten()
            .copied()
            .filter(|&cell| {
                pack.cells
                    .heights
                    .get(cell as usize)
                    .is_some_and(|&height| height >= SEA_LEVEL_PACK)
            })
            .collect();

        if let Some(feature) = features.get_mut(feature_index) {
            feature.outline_vertices = outline.iter().map(|&v| v as u32).collect();
            feature.area = area;
            if kind == FeatureKind::Lake {
                feature.shoreline = shoreline;
            }
        }
    }
}

/// Assign named groups to every feature once hydrology exists.
///
/// Port of JS `defineGroup` family. Lake groups consult evaporation
/// and flux, so rivers/lakes climate data must be generated first.
/// Culture-dependent naming stays deferred until Milestone C.
pub fn specify_groups(pack: &mut Pack) {
    const OCEAN_MIN_FRACTION: f64 = 25.0;
    const SEA_MIN_FRACTION: f64 = 1000.0;
    const CONTINENT_MIN_FRACTION: f64 = 10.0;
    const ISLAND_MIN_FRACTION: f64 = 1000.0;

    let total_cells = pack.cells.len().max(1);
    let mut previous_was_lake = false;

    for feature in pack.features.iter_mut() {
        previous_was_lake = match feature.kind {
            FeatureKind::Ocean => {
                feature.group = Some(
                    if feature.cell_count as f64 > total_cells as f64 / OCEAN_MIN_FRACTION {
                        FeatureGroup::Ocean
                    } else if feature.cell_count as f64 > total_cells as f64 / SEA_MIN_FRACTION {
                        FeatureGroup::Sea
                    } else {
                        FeatureGroup::Gulf
                    },
                );
                false
            }
            FeatureKind::Island => {
                feature.group = Some(if previous_was_lake {
                    FeatureGroup::LakeIsland
                } else if feature.cell_count as f64 > total_cells as f64 / CONTINENT_MIN_FRACTION {
                    FeatureGroup::Continent
                } else if feature.cell_count as f64 > total_cells as f64 / ISLAND_MIN_FRACTION {
                    FeatureGroup::Island
                } else {
                    FeatureGroup::Isle
                });
                false
            }
            FeatureKind::Lake => {
                feature.group = Some(lake_group(feature));
                true
            }
        };
    }
}

/// Lake subgroup from temperature, height, size, and water balance
/// (JS `defineLakeGroup`).
#[must_use]
fn lake_group(feature: &crate::modules::features::Feature) -> FeatureGroup {
    if feature.temperature < -3.0 {
        return FeatureGroup::Frozen;
    }
    if feature.lake_height.is_some_and(|h| h > 60.0)
        && feature.cell_count < 10
        && feature.first_cell.is_multiple_of(10)
    {
        return FeatureGroup::Lava;
    }

    if feature.inlets.is_empty() && feature.outlet.is_none() {
        if feature.evaporation > feature.flux * 4.0 {
            return FeatureGroup::Dry;
        }
        if feature.cell_count < 3 && feature.first_cell.is_multiple_of(10) {
            return FeatureGroup::Sinkhole;
        }
    }

    if feature.outlet.is_none() && feature.evaporation > feature.flux {
        return FeatureGroup::Salt;
    }

    FeatureGroup::Freshwater
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Grid;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use crate::modules::regraph::regraph;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn marked_pack(seed: [u8; 32]) -> Pack {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(6000, &mut rng, seed, 400, 300);
        let heights = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let mut pack = regraph(&grid);
        markup_pack(&mut pack, false, 400, 300);
        pack
    }

    #[test]
    fn every_pack_cell_has_a_feature_and_coast_distance() {
        let pack = marked_pack([91; 32]);
        for cell_id in 0..pack.cells.len() {
            assert!(pack.cells.feature_ids[cell_id] >= 1);
            let mark = pack.cells.coast_distances[cell_id];
            if pack.cells.heights[cell_id] >= SEA_LEVEL_PACK {
                assert!(
                    mark >= LAND_COAST || mark == UNMARKED || mark == LANDLOCKED,
                    "land cell {cell_id} mark {mark}"
                );
            }
        }
    }

    #[test]
    fn coastal_land_cells_have_havens() {
        let pack = marked_pack([92; 32]);
        for cell_id in 0..pack.cells.len() {
            if pack.cells.heights[cell_id] < SEA_LEVEL_PACK {
                continue;
            }
            let is_coastal = pack.cells.coast_distances[cell_id] == LAND_COAST;
            if is_coastal {
                assert_ne!(
                    pack.cells.haven_cells[cell_id], 0,
                    "coastal land cell {cell_id} lacks haven"
                );
                assert!(pack.cells.water_neighbor_counts[cell_id] >= 1);
            }
        }
    }

    #[test]
    fn lakes_have_shorelines_and_groups() {
        let mut pack = marked_pack([93; 32]);
        specify_groups(&mut pack);

        // Continents map should include at least one lake on many seeds.
        let mut lakes_found = 0_usize;
        let mut groups_assigned = 0_usize;
        for feature in pack.features.iter() {
            if feature.kind == FeatureKind::Lake {
                lakes_found += 1;
                if !feature.shoreline.is_empty() {
                    // Shoreline cells must be land.
                    assert!(
                        feature
                            .shoreline
                            .iter()
                            .all(|&c| pack.cells.heights[c as usize] >= SEA_LEVEL_PACK)
                    );
                }
            }
            if feature.group.is_some() {
                groups_assigned += 1;
            }
        }
        assert!(
            lakes_found > 0 || pack.features.len() < 5,
            "no lakes found on a continents map with {} features",
            pack.features.len()
        );
        // All non-sentinel features got groups from specify.
        assert_eq!(groups_assigned + 1, pack.features.len());
    }

    #[test]
    fn outlines_have_areas_for_non_ocean_features() {
        let pack = marked_pack([94; 32]);
        for feature in pack.features.iter() {
            if feature.kind != FeatureKind::Ocean {
                assert!(
                    feature.area > 0.0,
                    "feature {} ({:?}) area {}",
                    feature.index,
                    feature.kind,
                    feature.area
                );
            }
        }
    }
}
