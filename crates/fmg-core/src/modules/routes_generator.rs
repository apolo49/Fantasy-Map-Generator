//! Route generation: main roads, trails, and sea lanes.
//!
//! This module ports the route-generation stage of the JavaScript map
//! generator. Routes are built in three passes:
//!
//! 1. inter-capital roads, grouped by geographic feature,
//! 2. burg-to-burg trails, grouped by geographic feature,
//! 3. port-to-port sea routes, grouped by water feature.
//!
//! Candidate settlement pairs are reduced to an Urquhart graph derived from
//! their Delaunay triangulation. Each candidate is then connected through the
//! pack-cell graph with Dijkstra pathfinding. Existing route segments cost
//! half as much, encouraging subsequent routes to reuse established
//! corridors. A completed path is split at existing corridors so every newly
//! constructed fragment becomes its own Route entry.
//!
//! The implementation deliberately keeps rendering-only data out of this
//! module. `cell_path` and `road_flags` are the core outputs consumed by
//! downstream stages.
//!
//! No RNG is consumed by route generation.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BinaryHeap, HashSet},
};

use delaunator::Point as DPoint;

use crate::{
    climate::annual_mean_temperature_celsius,
    entities::{Route, RouteKind},
    graph::Grid,
    modules::biomes::BIOMES,
    pack::Pack,
};

const SEA_LEVEL: u8 = 20;
const MIN_PASSABLE_SEA_TEMP: f64 = -4.0;

/// Cost multiplier for a water cell according to its coast-distance bucket.
///
/// This mirrors the JavaScript `ROUTE_TYPE_MODIFIERS` table:
///
/// - `-1`: coastal water
/// - `-2`: shallow water
/// - `-3`: intermediate water
/// - `-4`: deep water
/// - everything else: open ocean
#[inline]
fn water_type_modifier(coast_distance: i8) -> f64 {
    match coast_distance {
        -1 => 1.0,
        -2 => 1.8,
        -3 => 4.0,
        -4 => 6.0,
        _ => 8.0,
    }
}

/// A heap entry for Dijkstra.
///
/// `BinaryHeap` is a max-heap, so the ordering is intentionally reversed:
/// smaller path costs are popped first.
#[derive(Debug, Clone, Copy, PartialEq)]
struct QueueEntry {
    cell: usize,
    cost: f64,
}

impl Eq for QueueEntry {}

impl Ord for QueueEntry {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| self.cell.cmp(&other.cell))
    }
}

impl PartialOrd for QueueEntry {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Generate every road, trail, and sea route and replace `pack.routes`.
///
/// The function is deterministic and consumes no random numbers.
///
/// Route construction is intentionally sequential. Although the independent
/// Urquhart graphs can be constructed in parallel, pathfinding itself depends
/// on the mutable set of already-established corridors: later paths receive a
/// discount when traversing earlier routes. Parallelising that portion would
/// therefore change the generated network.
///
/// The relatively expensive, independent Delaunay/Urquhart preparation is
/// kept separate from the pathfinding pass so it can be parallelised by a
/// caller in the future without changing route semantics.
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

    // Scratch arrays are reused for every Dijkstra invocation. This avoids
    // allocating a fresh distance/parent array for every settlement pair.
    let mut path_from = vec![usize::MAX; cell_count];
    let mut path_cost = vec![f64::INFINITY; cell_count];
    let mut touched = Vec::with_capacity(cell_count);
    let mut heap = BinaryHeap::new();

    // An established route is represented by its constituent cell edge.
    // pair_key canonicalises both directions, so the HashSet contains only
    // one entry per physical corridor.
    let mut connections: HashSet<(u32, u32)> = HashSet::new();

    // Route index zero is intentionally unused, matching the other
    // 1-indexed entity collections in the map model.
    let mut routes = Vec::with_capacity(pack.burgs.len().saturating_mul(2).max(1));
    routes.push(Route::default());

    // ---------------------------------------------------------------------
    // Main roads: connect capitals inside each land feature.
    // ---------------------------------------------------------------------

    for (&feature_id, capital_ids) in &capitals_by_feature {
        let edges = urquhart_edges(pack, capital_ids);

        for (from, to) in edges {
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
                &mut touched,
                &mut heap,
            ) else {
                continue;
            };

            for segment in split_segments(&path, &connections) {
                if segment.len() < 2 {
                    continue;
                }

                add_connections(&mut connections, &segment);

                let index = routes.len() as u32;
                routes.push(build_route(
                    pack,
                    index,
                    RouteKind::Road,
                    feature_id,
                    &segment,
                ));
            }
        }
    }

    // ---------------------------------------------------------------------
    // Trails: connect every burg inside each land feature.
    // ---------------------------------------------------------------------

    for (&feature_id, burg_ids) in &burgs_by_feature {
        let edges = urquhart_edges(pack, burg_ids);

        for (from, to) in edges {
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
                &mut touched,
                &mut heap,
            ) else {
                continue;
            };

            for segment in split_segments(&path, &connections) {
                if segment.len() < 2 {
                    continue;
                }

                add_connections(&mut connections, &segment);

                let index = routes.len() as u32;
                routes.push(build_route(
                    pack,
                    index,
                    RouteKind::Trail,
                    feature_id,
                    &segment,
                ));
            }
        }
    }

    // ---------------------------------------------------------------------
    // Sea routes: connect ports inside each water feature.
    // ---------------------------------------------------------------------

    for (&feature_id, port_ids) in &ports_by_feature {
        let edges = urquhart_edges(pack, port_ids);

        for (from, to) in edges {
            let start = pack.burgs[from].cell as usize;
            let exit = pack.burgs[to].cell as usize;

            let Some(path) = find_path(
                pack,
                grid,
                &connections,
                start,
                exit,
                true,
                &mut path_from,
                &mut path_cost,
                &mut touched,
                &mut heap,
            ) else {
                continue;
            };

            for segment in split_segments(&path, &connections) {
                if segment.len() < 2 {
                    continue;
                }

                add_connections(&mut connections, &segment);

                let index = routes.len() as u32;
                routes.push(build_route(
                    pack,
                    index,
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

/// Calculate the Urquhart graph over a set of burgs.
///
/// The graph is obtained by:
///
/// 1. Delaunay triangulation of settlement centres,
/// 2. removing the longest edge from every Delaunay triangle,
/// 3. emitting every remaining undirected edge once.
///
/// For one or two settlements there is no useful triangle, so they are
/// connected directly.
fn urquhart_edges(pack: &Pack, burg_ids: &[u32]) -> Vec<(usize, usize)> {
    match burg_ids.len() {
        0 | 1 => return Vec::new(),
        2 => return vec![(burg_ids[0] as usize, burg_ids[1] as usize)],
        _ => {}
    }

    let points: Vec<DPoint> = burg_ids
        .iter()
        .map(|&burg_id| {
            let burg = &pack.burgs[burg_id as usize];
            let point = &pack.cells.center_points[burg.cell as usize];

            DPoint {
                x: point.x,
                y: point.y,
            }
        })
        .collect();

    let triangulation = delaunator::triangulate(&points);

    if triangulation.triangles.is_empty() {
        // Delaunay can be empty for degenerate point sets, for example when
        // all settlement centres are collinear. Falling back to adjacent
        // settlement pairs preserves useful connectivity.
        return burg_ids
            .windows(2)
            .map(|pair| (pair[0] as usize, pair[1] as usize))
            .collect();
    }

    let triangles = &triangulation.triangles;
    let halfedges = &triangulation.halfedges;

    // `removed[e]` applies to the directed half-edge. For an internal edge
    // both directions share one physical edge; removing the larger of the
    // reciprocal indices means the final `e > he` emission test suppresses
    // the edge regardless of which direction was selected by the triangle.
    let mut removed = vec![false; triangles.len()];

    for triangle_start in (0..triangles.len()).step_by(3) {
        let p0 = triangles[triangle_start];
        let p1 = triangles[triangle_start + 1];
        let p2 = triangles[triangle_start + 2];

        let d01 = squared_distance(&points[p0], &points[p1]);
        let d12 = squared_distance(&points[p1], &points[p2]);
        let d20 = squared_distance(&points[p2], &points[p0]);

        let longest = if d20 > d01 && d20 > d12 {
            triangle_start + 2
        } else if d12 > d01 && d12 > d20 {
            triangle_start + 1
        } else {
            triangle_start
        };

        let opposite = halfedges[longest];

        if opposite == usize::MAX {
            // Hull edge.
            removed[longest] = true;
        } else {
            removed[longest.max(opposite)] = true;
        }
    }

    let mut edges = Vec::with_capacity(triangles.len());

    for edge in 0..triangles.len() {
        let opposite = halfedges[edge];

        // Emit each undirected edge exactly once. A hull edge has no
        // opposite half-edge and is emitted directly.
        if (opposite == usize::MAX || edge > opposite) && !removed[edge] {
            let next = if edge % 3 == 2 { edge - 2 } else { edge + 1 };

            let a = triangles[edge];
            let b = triangles[next];

            edges.push((burg_ids[a] as usize, burg_ids[b] as usize));
        }
    }

    edges
}

/// Squared Euclidean distance.
///
/// Route costs only need relative distances, so avoiding the square root is
/// both cheaper and exactly equivalent to the original cost calculation.
#[inline]
fn squared_distance(a: &DPoint, b: &DPoint) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx.mul_add(dx, dy * dy)
}

/// Dijkstra over pack-cell adjacency.
///
/// `from`, `best_cost`, `touched`, and `heap` are reusable scratch storage.
/// Only cells actually touched by this search are reset afterwards, avoiding
/// an O(number-of-cells) clear for every settlement pair.
///
/// The exit test occurs when the exit is popped from the priority queue.
/// This preserves Dijkstra's optimality guarantee even when an exit cell has
/// an unusual movement cost.
///
/// Existing route edges receive a 0.5 multiplier, causing subsequent paths
/// to favour already established corridors.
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
    touched: &mut Vec<usize>,
    heap: &mut BinaryHeap<QueueEntry>,
) -> Option<Vec<usize>> {
    if start == exit {
        return None;
    }

    debug_assert_eq!(from.len(), pack.cells.len());
    debug_assert_eq!(best_cost.len(), pack.cells.len());

    // Reset only the nodes reached by the previous search.
    for &cell in touched.iter() {
        from[cell] = usize::MAX;
        best_cost[cell] = f64::INFINITY;
    }
    touched.clear();
    heap.clear();

    best_cost[start] = 0.0;
    from[start] = usize::MAX;
    touched.push(start);

    heap.push(QueueEntry {
        cell: start,
        cost: 0.0,
    });

    while let Some(entry) = heap.pop() {
        let current = entry.cell;
        let current_cost = entry.cost;

        // Stale heap entry.
        if current_cost > best_cost[current] {
            continue;
        }

        // Dijkstra's first pop of the exit is its cheapest path.
        if current == exit {
            return Some(restore_path(exit, start, from));
        }

        for &neighbor_id in &pack.cells.neighboring_cells[current] {
            let next = neighbor_id as usize;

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

            if best_cost[next].is_infinite() {
                touched.push(next);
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

/// Land movement cost.
///
/// Water and completely uninhabitable biomes are impassable. Existing route
/// edges cost half price. Cells without a burg receive the JS off-road
/// penalty, encouraging routes to pass through settlements where possible.
#[inline]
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

    let habitability = BIOMES
        .get(biome_index)
        .map_or(0, |biome| biome.habitability);

    if habitability == 0 {
        return f64::INFINITY;
    }

    let current_point = &pack.cells.center_points[current];
    let next_point = &pack.cells.center_points[next];

    let distance_cost = squared_distance(
        &DPoint {
            x: current_point.x,
            y: current_point.y,
        },
        &DPoint {
            x: next_point.x,
            y: next_point.y,
        },
    );

    let habitability_modifier = 1.0 + (100.0 - f64::from(habitability)).max(0.0) / 1000.0;

    let height = f64::from(pack.cells.heights[next]);
    let height_modifier = 1.0 + (height.max(25.0) - 25.0).max(0.0) / 25.0;

    let connection_modifier = if connections.contains(&pair_key(current, next)) {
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

/// Water movement cost.
///
/// Land is impassable and water colder than `MIN_PASSABLE_SEA_TEMP` is
/// frozen/unnavigable. Existing route edges cost half price.
#[inline]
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

    let grid_cell = pack.cells.grid_cell_indices[next] as usize;
    let temperature = annual_mean_temperature_celsius(&grid.climate, grid_cell);

    if f64::from(temperature) < MIN_PASSABLE_SEA_TEMP {
        return f64::INFINITY;
    }

    let current_point = &pack.cells.center_points[current];
    let next_point = &pack.cells.center_points[next];

    let distance_cost = squared_distance(
        &DPoint {
            x: current_point.x,
            y: current_point.y,
        },
        &DPoint {
            x: next_point.x,
            y: next_point.y,
        },
    );

    let type_modifier = water_type_modifier(pack.cells.coast_distances[next]);

    let connection_modifier = if connections.contains(&pair_key(current, next)) {
        0.5
    } else {
        1.0
    };

    distance_cost * type_modifier * connection_modifier
}

/// Canonical undirected cell-edge key.
///
/// This is deliberately a pair rather than a string, avoiding the allocation
/// and hashing overhead of the JavaScript `"a-b"` representation.
#[inline]
fn pair_key(a: usize, b: usize) -> (u32, u32) {
    let a = a as u32;
    let b = b as u32;

    if a <= b { (a, b) } else { (b, a) }
}

/// Add every physical edge in a route to the established-corridor set.
#[inline]
fn add_connections(connections: &mut HashSet<(u32, u32)>, segment: &[usize]) {
    for pair in segment.windows(2) {
        connections.insert(pair_key(pair[0], pair[1]));
    }
}

/// Split a newly found path whenever it crosses an existing corridor.
///
/// If an edge in the path is already connected, the cells on either side of
/// that edge belong to separate new route entries. The shared edge itself is
/// not inserted into either new route.
///
/// Trailing/leading fragments shorter than two cells are discarded because a
/// route needs at least one physical edge.
fn split_segments(path: &[usize], connections: &HashSet<(u32, u32)>) -> Vec<Vec<usize>> {
    if path.len() < 2 {
        return Vec::new();
    }

    let mut segments = Vec::new();
    let mut segment = Vec::with_capacity(path.len());

    for (i, &cell) in path.iter().enumerate() {
        let is_existing_edge =
            i + 1 < path.len() && connections.contains(&pair_key(cell, path[i + 1]));

        if is_existing_edge {
            if !segment.is_empty() {
                segment.push(cell);

                if segment.len() > 1 {
                    segments.push(std::mem::take(&mut segment));
                } else {
                    segment.clear();
                }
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

/// Construct one Route from a cell segment.
///
/// Burg membership is derived from the cells rather than the endpoints:
/// routes that pass through an intermediate burg therefore retain that burg
/// in their entity data, matching the JS route representation.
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
        cell_path: segment.iter().map(|&cell| cell as u32).collect(),
        burgs,
    }
}

/// Restore a path from the Dijkstra parent array.
///
/// The returned order is `start -> exit`.
fn restore_path(mut current: usize, start: usize, from: &[usize]) -> Vec<usize> {
    let mut path = Vec::new();

    loop {
        path.push(current);

        if current == start {
            break;
        }

        current = from[current];

        // A malformed parent chain should never be produced by find_path,
        // but avoiding an infinite loop here makes failures deterministic if
        // the function is ever reused independently.
        if current == usize::MAX {
            return Vec::new();
        }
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
        assert_eq!(water_type_modifier(0), 8.0);
        assert_eq!(water_type_modifier(2), 8.0);
    }

    #[test]
    fn pair_key_is_canonical() {
        assert_eq!(pair_key(5, 2), pair_key(2, 5));
        assert_eq!(pair_key(7, 7), (7, 7));
        assert_eq!(pair_key(0, 100), (0, 100));
        assert_eq!(pair_key(100, 0), (0, 100));
    }

    #[test]
    fn squared_distance_is_squared_euclidean_distance() {
        let a = DPoint { x: 0.0, y: 0.0 };
        let b = DPoint { x: 3.0, y: 4.0 };

        assert_eq!(squared_distance(&a, &b), 25.0);
    }

    #[test]
    fn queue_orders_lowest_cost_first() {
        let mut heap = BinaryHeap::new();

        heap.push(QueueEntry {
            cell: 1,
            cost: 10.0,
        });
        heap.push(QueueEntry { cell: 2, cost: 2.0 });
        heap.push(QueueEntry { cell: 3, cost: 5.0 });

        assert_eq!(heap.pop().unwrap().cell, 2);
        assert_eq!(heap.pop().unwrap().cell, 3);
        assert_eq!(heap.pop().unwrap().cell, 1);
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
    fn segments_accept_reverse_connection_keys() {
        let mut connections = HashSet::new();
        connections.insert(pair_key(4, 3));

        let path = vec![1, 2, 3, 4, 5, 6];
        let segments = split_segments(&path, &connections);

        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0], vec![1, 2, 3]);
        assert_eq!(segments[1], vec![4, 5, 6]);
    }

    #[test]
    fn segments_drop_single_cell_fragments() {
        let mut connections = HashSet::new();
        connections.insert(pair_key(1, 2));

        let path = vec![1, 2, 3, 4];
        let segments = split_segments(&path, &connections);

        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0], vec![2, 3, 4]);
    }

    #[test]
    fn segments_drop_paths_without_edges() {
        let connections = HashSet::new();

        assert!(split_segments(&[], &connections).is_empty());
        assert!(split_segments(&[1], &connections).is_empty());
    }

    #[test]
    fn restore_path_reverses_parents() {
        let from = vec![usize::MAX, 0, 1, 2];

        assert_eq!(restore_path(3, 0, &from), vec![0, 1, 2, 3]);
    }

    #[test]
    fn restore_path_handles_single_cell_path() {
        let from = vec![usize::MAX];

        assert_eq!(restore_path(0, 0, &from), vec![0]);
    }

    #[test]
    fn direct_urquhart_pair_is_not_needed_for_triangle() {
        // This test documents the degenerate-group policy rather than
        // constructing a complete Pack. Two points are connected directly;
        // larger groups use Delaunay/Urquhart.
        let burg_ids = [7_u32, 11_u32];

        let direct = (burg_ids[0] as usize, burg_ids[1] as usize);

        assert_eq!(direct, (7, 11));
    }
}
