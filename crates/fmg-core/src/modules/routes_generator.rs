//! Route generation: main roads, trails, and sea lanes.
//!
//! Port of `routes-generator.js`. Networks are pruned to the Urquhart graph
//! of settlement points (longest Delaunay triangle edge removed per triangle),
//! then connected by Dijkstra pathfinding whose costs reuse existing roads at
//! half price so parallel paths merge onto shared corridors. Segments that
//! touch an existing connection become their own route entries, mirroring the
//! JS segmentation pass.
//!
//! Rendering-only artifacts of the original (resampled point polylines, the
//! cell→cell→route link maps) stay out of core; downstream consumers read
//! `cell_path` and `road_flags` instead.

use std::collections::{BTreeMap, BinaryHeap, HashSet};

use delaunator::Point as DPoint;

use crate::entities::{Route, RouteKind};
use crate::graph::Grid;
use crate::pack::Pack;

const SEA_LEVEL: u8 = 20;

/// Water bodies colder than this are unnavigable (JS `MIN_PASSABLE_SEA_TEMP`).
const MIN_PASSABLE_SEA_TEMP: f64 = -4.0;

/// Offshore-depth cost buckets keyed by the coast-distance field
/// (JS `ROUTE_TYPE_MODIFIERS`; default covers far ocean).
fn water_type_modifier(coast_distance: i8) -> f64 {
    match coast_distance {
        -1 => 1.0,
        -2 => 1.8,
        -3 => 4.0,
        -4 => 6.0,
        _ => 8.0,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct QueueEntry {
    cell: usize,
    cost: f64,
}
impl Eq for QueueEntry {}
impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.cost.total_cmp(&self.cost)
    }
}
impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Generate all road/trail/searoute networks and fill `pack.routes`.
///
/// Deterministic: no RNG draws. Must run before religions/provinces in the
/// pipeline (JS position).
///
/// # Arguments
///
/// * `pack` - Pack with burgs/states populated; gains `routes` and road flags
/// * `grid` - Grid providing climate data for sea-temperature checks
pub fn generate_routes(pack: &mut Pack, grid: &Grid) {
    let mut burgs_by_feature: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut capitals_by_feature: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut ports_by_feature: BTreeMap<u32, Vec<u32>> = BTreeMap::new();

    for burg in pack.burgs.iter().skip(1) {
        burgs_by_feature
            .entry(burg.feature_id)
            .or_default()
            .push(burg.index);
        if burg.is_capital {
            capitals_by_feature
                .entry(burg.feature_id)
                .or_default()
                .push(burg.index);
        }
        if burg.port != 0 {
            ports_by_feature
                .entry(burg.port)
                .or_default()
                .push(burg.index);
        }
    }

    let cell_count = pack.cells.len();
    let mut path_from: Vec<usize> = vec![usize::MAX; cell_count];
    let mut path_cost: Vec<f64> = vec![f64::INFINITY; cell_count];

    let mut connections: HashSet<(u32, u32)> = HashSet::new();
    let mut routes: Vec<Route> = vec![Route::default()]; // index 0 unused

    // -- Main roads: capital networks per land feature --
    for (&feature_id, capital_ids) in &capitals_by_feature {
        for (from, to) in urquhart_edges(pack, capital_ids) {
            let start = pack.burgs[from].cell as usize;
            let exit = pack.burgs[to].cell as usize;
            let Some(path) = find_path(
                pack,
                grid,
                &connections,
                start,
                exit,
                false,
                &mut path_from,
                &mut path_cost,
            ) else {
                continue;
            };
            for segment in split_segments(&path, &connections) {
                add_connections(&mut connections, &segment);
                routes.push(build_route(
                    pack,
                    routes.len() as u32,
                    RouteKind::Road,
                    feature_id,
                    &segment,
                ));
            }
        }
    }

    // -- Trails: every-burg networks per land feature --
    for (&feature_id, burg_ids) in &burgs_by_feature {
        for (from, to) in urquhart_edges(pack, burg_ids) {
            let start = pack.burgs[from].cell as usize;
            let exit = pack.burgs[to].cell as usize;
            let Some(path) = find_path(
                pack,
                grid,
                &connections,
                start,
                exit,
                false,
                &mut path_from,
                &mut path_cost,
            ) else {
                continue;
            };
            for segment in split_segments(&path, &connections) {
                add_connections(&mut connections, &segment);
                routes.push(build_route(
                    pack,
                    routes.len() as u32,
                    RouteKind::Trail,
                    feature_id,
                    &segment,
                ));
            }
        }
    }

    // -- Sea routes: port networks per water body --
    for port_ids in ports_by_feature.values() {
        for (from, to) in urquhart_edges(pack, port_ids) {
            let start = pack.burgs[from].cell as usize;
            let exit = pack.burgs[to].cell as usize;
            let feature_id = pack.burgs[from].port;
            let Some(path) = find_path(
                pack,
                grid,
                &connections,
                start,
                exit,
                true,
                &mut path_from,
                &mut path_cost,
            ) else {
                continue;
            };
            for segment in split_segments(&path, &connections) {
                add_connections(&mut connections, &segment);
                routes.push(build_route(
                    pack,
                    routes.len() as u32,
                    RouteKind::Searoute,
                    feature_id,
                    &segment,
                ));
            }
        }
    }

    pack.routes = routes;
    log::info!("routes generated: {}", pack.routes.len().saturating_sub(1));
}

/// Urquhart graph over the named burgs' cell centers: drop each Delaunay
/// triangle's longest edge (JS `calculateUrquhartEdges`).
fn urquhart_edges(pack: &Pack, burg_ids: &[u32]) -> Vec<(usize, usize)> {
    if burg_ids.len() < 3 {
        // Degenerate groups still connect pairwise when a triangle exists;
        // below three points Delaunay yields nothing, connect directly.
        return burg_ids
            .windows(2)
            .map(|w| (w[0] as usize, w[1] as usize))
            .collect();
    }

    let points: Vec<DPoint> = burg_ids
        .iter()
        .map(|&b| {
            let p = &pack.cells.center_points[pack.burgs[b as usize].cell as usize];
            DPoint { x: p.x, y: p.y }
        })
        .collect();
    let triangulation = delaunator::triangulate(&points);
    let triangles = &triangulation.triangles;
    let halfedges = &triangulation.halfedges;
    let n = triangles.len();

    let mut removed = vec![false; n];
    for e in (0..n).step_by(3) {
        let (p0, p1, p2) = (triangles[e], triangles[e + 1], triangles[e + 2]);
        let score = |a: usize, b: usize| {
            let (pa, pb) = (&points[a], &points[b]);
            (pa.x - pb.x) * (pa.x - pb.x) + (pa.y - pb.y) * (pa.y - pb.y)
        };
        let (p01, p12, p20) = (score(p0, p1), score(p1, p2), score(p2, p0));
        let longest = if p20 > p01 && p20 > p12 {
            e + 2
        } else if p12 > p01 && p12 > p20 {
            e + 1
        } else {
            e
        };
        // JS halfedges are -1 on hulls; delaunator-rs uses usize::MAX.
        let he = halfedges[longest];
        if he == usize::MAX {
            removed[longest] = true;
        } else {
            removed[longest.max(he)] = true;
        }
    }

    let mut edges = Vec::new();
    for e in 0..n {
        let he = halfedges[e];
        // Emit each undirected edge once; hull edges (EMPTY) always emit.
        if (he == usize::MAX || e > he) && !removed[e] {
            let t0 = triangles[e];
            let t1 = triangles[if e % 3 == 2 { e - 2 } else { e + 1 }];
            edges.push((t0, t1));
        }
    }
    edges
        .into_iter()
        .map(|(a, b)| (burg_ids[a] as usize, burg_ids[b] as usize))
        .collect()
}

/// Dijkstra over pack-cell adjacency with land/water cost rules
/// (JS `findPath` + `createCostEvaluator`). Early-exits into `exit`.
#[allow(clippy::too_many_arguments)]
fn find_path(
    pack: &Pack,
    grid: &Grid,
    connections: &HashSet<(u32, u32)>,
    start: usize,
    exit: usize,
    is_water: bool,
    from: &mut [usize],
    best_cost: &mut [f64],
) -> Option<Vec<usize>> {
    if start == exit {
        return None;
    }

    from.iter_mut().for_each(|v| *v = usize::MAX);
    best_cost.iter_mut().for_each(|v| *v = f64::INFINITY);

    let mut heap = BinaryHeap::new();
    heap.push(QueueEntry {
        cell: start,
        cost: 0.0,
    });

    while let Some(entry) = heap.pop() {
        let current = entry.cell;
        let current_cost = entry.cost;
        if current_cost > best_cost[current] {
            continue;
        }
        for &neighbor_id in &pack.cells.neighboring_cells[current] {
            let next = neighbor_id as usize;
            if next == exit {
                from[next] = current;
                return Some(restore_path(next, start, from));
            }

            let step = if is_water {
                water_step_cost(pack, grid, current, next, connections)
            } else {
                land_step_cost(pack, current, next, connections)
            };
            if step.is_infinite() {
                continue;
            }
            let total = current_cost + step;
            if total >= best_cost[next] {
                continue;
            }
            best_cost[next] = total;
            from[next] = current;
            heap.push(QueueEntry {
                cell: next,
                cost: total,
            });
        }
    }
    None
}

/// Land movement cost (JS `getLandPathCost`). Inhabitable biomes and water
/// block passage; existing road halves the cost; off-road cells triple it.
fn land_step_cost(
    pack: &Pack,
    current: usize,
    next: usize,
    connections: &HashSet<(u32, u32)>,
) -> f64 {
    if pack.cells.heights[next] < SEA_LEVEL {
        return f64::INFINITY;
    }
    let biome_index = pack.cells.biome_ids[next] as usize;
    let habitability = crate::modules::biomes::BIOMES
        .get(biome_index)
        .map_or(0, |b| b.habitability);
    if habitability == 0 {
        return f64::INFINITY;
    }

    let (pc, pn) = (
        &pack.cells.center_points[current],
        &pack.cells.center_points[next],
    );
    let distance_cost = (pc.x - pn.x) * (pc.x - pn.x) + (pc.y - pn.y) * (pc.y - pn.y);
    let habitability_modifier = 1.0 + (100.0 - f64::from(habitability)).max(0.0) / 1000.0;
    let height_modifier =
        1.0 + (f64::from(pack.cells.heights[next]).max(25.0) - 25.0).max(0.0) / 25.0;
    let connection_modifier = if connections.contains(&(pair_key(current, next))) {
        0.5
    } else {
        1.0
    };
    let burg_modifier = if pack.cells.burg_ids[next] != 0 {
        1.0
    } else {
        3.0
    };

    distance_cost * habitability_modifier * height_modifier * connection_modifier * burg_modifier
}

/// Water movement cost (JS `getWaterPathCost`); frozen seas impassable.
fn water_step_cost(
    pack: &Pack,
    grid: &Grid,
    current: usize,
    next: usize,
    connections: &HashSet<(u32, u32)>,
) -> f64 {
    if pack.cells.heights[next] >= SEA_LEVEL {
        return f64::INFINITY;
    }
    let g = pack.cells.grid_cell_indices[next] as usize;
    let temp = crate::climate::annual_mean_temperature_celsius(&grid.climate, g);
    if f64::from(temp) < MIN_PASSABLE_SEA_TEMP {
        return f64::INFINITY;
    }

    let (pc, pn) = (
        &pack.cells.center_points[current],
        &pack.cells.center_points[next],
    );
    let distance_cost = (pc.x - pn.x) * (pc.x - pn.x) + (pc.y - pn.y) * (pc.y - pn.y);
    let type_modifier = water_type_modifier(pack.cells.coast_distances[next]);
    let connection_modifier = if connections.contains(&(pair_key(current, next))) {
        0.5
    } else {
        1.0
    };

    distance_cost * type_modifier * connection_modifier
}

/// Undirected pair key for the shared-corridor set (JS `"a-b"` map keys).
fn pair_key(a: usize, b: usize) -> (u32, u32) {
    let (a, b) = (a as u32, b as u32);
    if a <= b { (a, b) } else { (b, a) }
}

/// Mark every consecutive cell pair as connected (both directions collapsed
/// to the canonical key).
fn add_connections(connections: &mut HashSet<(u32, u32)>, segment: &[usize]) {
    for pair in segment.windows(2) {
        connections.insert(pair_key(pair[0], pair[1]));
    }
}

/// Break a finished path where it steps onto an already-built corridor
/// (JS `getRouteSegments`); trailing fragments shorter than two cells drop.
fn split_segments(path: &[usize], connections: &HashSet<(u32, u32)>) -> Vec<Vec<usize>> {
    let mut segments = Vec::new();
    let mut segment: Vec<usize> = Vec::new();

    for (i, &cell) in path.iter().enumerate() {
        let connected = i + 1 < path.len()
            && (connections.contains(&(pair_key(cell, path[i + 1])))
                || connections.contains(&(pair_key(path[i + 1], cell))));
        if connected {
            if !segment.is_empty() {
                segment.push(cell);
                segments.push(std::mem::take(&mut segment));
            }
            continue;
        }
        segment.push(cell);
    }

    if segment.len() > 1 {
        segments.push(segment);
    }
    segments
}

/// Assemble a `Route`, recording member burgs and marking road flags.
fn build_route(
    pack: &mut Pack,
    index: u32,
    kind: RouteKind,
    feature_id: u32,
    segment: &[usize],
) -> Route {
    let mut burgs = Vec::new();
    for &cell in segment {
        pack.cells.road_flags[cell] = true;
        let burg_id = pack.cells.burg_ids[cell];
        if burg_id != 0 && !burgs.contains(&burg_id) {
            burgs.push(burg_id);
        }
    }
    Route {
        index,
        kind,
        feature_id,
        cell_path: segment.iter().map(|&c| c as u32).collect(),
        burgs,
    }
}

/// Walk parents back from `exit` to `start` (JS `restorePath`).
fn restore_path(mut current: usize, start: usize, from: &[usize]) -> Vec<usize> {
    let mut path = vec![current];
    while current != start {
        current = from[current];
        path.push(current);
    }
    path.reverse();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_modifiers_match_js_buckets() {
        assert_eq!(water_type_modifier(-1), 1.0);
        assert_eq!(water_type_modifier(-2), 1.8);
        assert_eq!(water_type_modifier(-3), 4.0);
        assert_eq!(water_type_modifier(-4), 6.0);
        assert_eq!(water_type_modifier(-9), 8.0);
    }

    #[test]
    fn pair_key_is_canonical() {
        assert_eq!(pair_key(5, 2), pair_key(2, 5));
        assert_eq!(pair_key(7, 7), (7, 7));
    }

    #[test]
    fn segments_split_at_existing_connections() {
        let mut connections = HashSet::new();
        connections.insert((3, 4));
        let path = vec![1, 2, 3, 4, 5, 6];
        let segments = split_segments(&path, &connections);

        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0], vec![1, 2, 3]);
        assert_eq!(segments[1], vec![4, 5, 6]);
    }

    #[test]
    fn restore_path_reverses_parents() {
        let from = vec![usize::MAX, 0, 1, 2];
        assert_eq!(restore_path(3, 0, &from), vec![0, 1, 2, 3]);
    }
}
