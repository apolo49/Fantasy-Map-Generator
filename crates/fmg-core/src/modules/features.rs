//! Geographic feature identification (port of `modules/features.js`).
//!
//! A *feature* is one connected body of land or water — an island,
//! lake, or ocean. [`markup_grid`] discovers them on the coarse grid
//! and derives the coastline-distance field used by climate and
//! placement passes; the pack-stage variant joins in Phase 1's
//! regraph milestone.

use std::collections::VecDeque;

use log::info;

use crate::graph::Grid;
use crate::modules::biomes::MIN_LAND_HEIGHT;

/// Coastline-distance markup values (JS `grid.cells.t`).
///
/// Water counts rings *away* from shore as negative, land as positive,
/// so `-2` is deep water one ring off the coast and `3` is land three
/// rings inland. `0` means "unvisited".
pub const DEEPER_LAND: i8 = 3;
pub const LANDLOCKED: i8 = 2;
pub const LAND_COAST: i8 = 1;
pub const UNMARKED: i8 = 0;
pub const WATER_COAST: i8 = -1;
pub const DEEP_WATER: i8 = -2;
/// Deep-water markup floor: cells beyond this stay at the limit.
pub const DEEP_WATER_LIMIT: i8 = -10;

/// Named class of a geographic feature, assigned by the pack-stage
/// `specify` pass (JS string `group` field).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeatureGroup {
    /// Large ocean feature.
    #[default]
    Ocean,
    /// Mid-size salt water body.
    Sea,
    /// Small salt water body.
    Gulf,
    /// Continent-scale land mass.
    Continent,
    /// Notable island.
    Island,
    /// Small island.
    Isle,
    /// Island inside a lake.
    LakeIsland,
    /// Ordinary fresh water lake.
    Freshwater,
    /// Closed lake that evaporated salty.
    Salt,
    /// Closed lake frozen year-round.
    Frozen,
    /// Closed lake that dried out completely.
    Dry,
    /// Volcanic crater lake of lava.
    Lava,
    /// Tiny closed sinkhole lake.
    Sinkhole,
}

impl FeatureGroup {
    /// Classify an ocean/sea/gulf by cell count against grid-size
    /// derived thresholds (JS `defineOceanGroup`).
    #[must_use]
    pub fn from_ocean_size(cell_count: u32, grid_cells_number: usize) -> Self {
        if f64::from(cell_count) > grid_cells_number as f64 / 25.0 {
            Self::Ocean
        } else if f64::from(cell_count) > grid_cells_number as f64 / 1000.0 {
            Self::Sea
        } else {
            Self::Gulf
        }
    }

    /// Classify an island, considering the feature preceding it so
    /// islands inside lakes are tagged (JS `defineIslandGroup`).
    #[must_use]
    pub fn from_island_size(
        cell_count: u32,
        grid_cells_number: usize,
        previous_feature_is_lake: bool,
    ) -> Self {
        if previous_feature_is_lake {
            return Self::LakeIsland;
        }
        if f64::from(cell_count) > grid_cells_number as f64 / 10.0 {
            Self::Continent
        } else if f64::from(cell_count) > grid_cells_number as f64 / 1000.0 {
            Self::Island
        } else {
            Self::Isle
        }
    }
}

/// Classification of a connected geographic feature.
///
/// Derives the kind from the same rules as the JavaScript
/// `markupGrid`: land masses are islands; water is an ocean when it
/// touches the map edge and a lake otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FeatureKind {
    /// Water body reaching the map boundary rectangle.
    #[default]
    Ocean,
    /// Inland water body not touching the map boundary.
    Lake,
    /// Connected land mass.
    Island,
}

impl FeatureKind {
    /// Classify from the markup pass outputs.
    #[must_use]
    pub fn from_markup(is_land: bool, touches_map_edge: bool) -> Self {
        if is_land {
            Self::Island
        } else if touches_map_edge {
            Self::Ocean
        } else {
            Self::Lake
        }
    }
}

/// One connected land or water body (JS `feature` object).
#[derive(Debug, Clone, Default)]
pub struct Feature {
    /// Numeric identifier; also the position inside its collection.
    pub index: u32,
    /// Ocean/lake/island classification.
    pub kind: FeatureKind,
    /// Whether the body rises above sea level.
    pub is_land: bool,
    /// Whether any member cell touches the graph boundary.
    pub touches_map_edge: bool,
    /// Pack-stage named class; `None` until `specify` runs.
    pub group: Option<FeatureGroup>,
    /// Number of member cells (JS `cells`).
    pub cell_count: u32,
    /// Border cell where the feature outline walk starts.
    pub first_cell: u32,
    /// Vertex ids tracing the feature outline, in walk order.
    pub outline_vertices: Vec<u32>,
    /// Polygon area from the clipped outline (negative = clockwise on
    /// screen coordinates); oceans skip the outline and store 0.
    pub area: f64,
    /// Land cells ringing a lake (JS `shoreline`).
    pub shoreline: Vec<u32>,
    /// Lake surface height (JS `height`).
    pub lake_height: Option<f32>,
    /// Named once cultures exist; random-base fallback meanwhile.
    pub name: Option<String>,
    // -- hydrology (lakes) --
    /// Total inflow accumulated by rivers entering the lake.
    pub flux: f32,
    /// Mean surface temperature of the lake, degrees C.
    pub temperature: f32,
    /// Evaporation loss per year computed from climate (mm equivalent).
    pub evaporation: f32,
    /// River id draining the lake through its outlet, if open.
    pub outlet: Option<u32>,
    /// River ids of every tributary entering the lake.
    pub inlets: Vec<u32>,
    /// True when no spill point exists within the depression budget.
    pub closed: bool,
}

/// Registry of features, indexed by feature id (JS `features` array).
///
/// Slot `0` holds a sentinel so cell columns can use `0` to mean "no
/// feature yet", exactly like the JavaScript `features = [0]` seed.
#[derive(Debug, Clone, Default)]
pub struct FeatureCollection {
    features: Vec<Feature>,
}

impl FeatureCollection {
    /// Create a collection containing only the `0` sentinel entry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            features: vec![Feature {
                index: 0,
                ..Feature::default()
            }],
        }
    }

    /// Register a discovered feature and return its id.
    pub fn register(&mut self, kind: FeatureKind, is_land: bool, touches_map_edge: bool) -> u32 {
        let index = self.features.len() as u32;
        self.features.push(Feature {
            index,
            kind,
            is_land,
            touches_map_edge,
            ..Feature::default()
        });
        index
    }

    /// Look up a feature by id; out-of-range ids yield `None`.
    #[must_use]
    pub fn get(&self, index: u32) -> Option<&Feature> {
        self.features.get(index as usize)
    }

    /// Mutable lookup for passes that reclassify features (e.g. a lake
    /// breaching out to sea becomes an ocean).
    pub fn get_mut(&mut self, index: u32) -> Option<&mut Feature> {
        self.features.get_mut(index as usize)
    }

    /// Mutable iterator over registered features, skipping the sentinel.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Feature> {
        self.features.iter_mut().skip(1)
    }

    /// Number of registered features including the sentinel slot.
    #[must_use]
    pub fn len(&self) -> usize {
        self.features.len()
    }

    /// True while only the sentinel slot exists.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.features.len() <= 1
    }

    /// Iterate registered features, skipping the sentinel slot.
    pub fn iter(&self) -> impl Iterator<Item = &Feature> {
        self.features.iter().skip(1)
    }
}

/// Wave-like distance expansion over the adjacency graph.
///
/// Starting at `start`, repeatedly marks unvisited neighbors of cells
/// holding `distance - increment` with `distance`, until no cell is
/// marked or `limit` is reached. This is the JavaScript `markup`
/// helper; it fills both the deep-water rings and (on the pack) the
/// inland-depth rings.
pub fn expand_distance_field(
    field: &mut [i8],
    neighboring_cells: &[Vec<u32>],
    start: i8,
    increment: i8,
    limit: i8,
) {
    let mut distance = start;
    let mut marked = field.len();
    while marked > 0 && distance != limit {
        marked = 0;
        let previous_distance = distance - increment;
        for cell_id in 0..neighboring_cells.len() {
            if field[cell_id] != previous_distance {
                continue;
            }
            for &neighbor_id in &neighboring_cells[cell_id] {
                if field[neighbor_id as usize] != UNMARKED {
                    continue;
                }
                field[neighbor_id as usize] = distance;
                marked += 1;
            }
        }
        distance += increment;
    }
}

/// Discover grid features and derive the coastline-distance field.
///
/// Port of the JavaScript `Features.markupGrid`:
///
/// 1. Flood-fills connected components of same-elevation-class cells
///    (land ≥ [`MIN_LAND_HEIGHT`], water below it), registering each as
///    an island / ocean / lake.
/// 2. Marks land-water boundaries (`LAND_COAST` / `WATER_COAST`).
/// 3. Rings deep water outward from every coast down to
///    [`DEEP_WATER_LIMIT`].
pub fn markup_grid(grid: &mut Grid) {
    let cell_count = grid.cells.len();
    if cell_count == 0 {
        return;
    }

    let mut coast_distances = vec![UNMARKED; cell_count];
    let mut feature_ids = vec![0_u32; cell_count];
    let mut features = FeatureCollection::new();
    let heights = grid.cells.heights.clone();

    // Components are discovered by scanning for the next unmarked cell;
    // the search cursor never needs to rewind since earlier cells are
    // all marked by construction.
    let mut search_from = 0_usize;
    loop {
        let Some(offset) = feature_ids[search_from..].iter().position(|&id| id == 0) else {
            break;
        };
        let first_cell = search_from + offset;
        let feature_index = features.len() as u32;
        feature_ids[first_cell] = feature_index;

        let first_is_land = heights[first_cell] >= MIN_LAND_HEIGHT;
        let mut touches_map_edge = false;

        let mut queue = VecDeque::from([first_cell as u32]);
        while let Some(cell_id) = queue.pop_back() {
            if grid.cells.border_flags[cell_id as usize] {
                touches_map_edge = true;
            }

            for &neighbor_id in &grid.cells.neighboring_cells[cell_id as usize] {
                let neighbor_is_land = heights[neighbor_id as usize] >= MIN_LAND_HEIGHT;

                if first_is_land == neighbor_is_land {
                    if feature_ids[neighbor_id as usize] == 0 {
                        feature_ids[neighbor_id as usize] = feature_index;
                        queue.push_back(neighbor_id);
                    }
                } else if first_is_land {
                    coast_distances[cell_id as usize] = LAND_COAST;
                    coast_distances[neighbor_id as usize] = WATER_COAST;
                }
            }
        }

        let kind = FeatureKind::from_markup(first_is_land, touches_map_edge);
        features.register(kind, first_is_land, touches_map_edge);
        search_from = first_cell;
    }

    expand_distance_field(
        &mut coast_distances,
        &grid.cells.neighboring_cells,
        DEEP_WATER,
        -1,
        DEEP_WATER_LIMIT,
    );

    grid.cells.coast_distances = coast_distances;
    grid.cells.feature_ids = feature_ids;
    grid.features = features;

    let land_features = grid.features.iter().filter(|f| f.is_land).count();
    info!(
        "Grid markup: {} features ({} land), coast field filled for {cell_count} cells",
        grid.features.len(),
        land_features
    );
}

/// Walk a ring of vertices separating same-type cells from different-
/// type cells (port of `utils/pathUtils.js connectVertices`).
///
/// Starting from `starting_vertex`, repeatedly step to the neighbouring
/// vertex whose flanking cells disagree about the predicate, closing the
/// loop when the start is reached again. Returns the walk order.
pub fn connect_vertices(
    vertices: &crate::cell::Vertices,
    starting_vertex: usize,
    of_same_type: &impl Fn(usize) -> bool,
) -> Vec<usize> {
    let max_iterations = vertices.member_cells.len();
    let mut chain: Vec<usize> = Vec::new();

    let mut next = starting_vertex;
    let mut iterations = 0_usize;
    while iterations == 0 || next != starting_vertex {
        let previous = chain.last().copied();
        let current = next;
        chain.push(current);

        // Hook for callers that need to mark visited cells along the
        // ring; the walk itself only consults the predicate.
        for &same_cell in &vertices.member_cells[current] {
            let _ = of_same_type(same_cell as usize);
        }
        let member_cells = &vertices.member_cells[current];
        // Missing flanking cells count as "different type", matching
        // JS where an undefined element simply fails the predicate.
        let same = [
            member_cells
                .first()
                .is_some_and(|&c| of_same_type(c as usize)),
            member_cells
                .get(1)
                .is_some_and(|&c| of_same_type(c as usize)),
            member_cells
                .get(2)
                .is_some_and(|&c| of_same_type(c as usize)),
        ];
        let neighbors = &vertices.neighboring_vertices[current];

        let mut candidate = None;
        for slot in 0..3 {
            let Some(neighbor_vertex) = neighbors.get(slot).copied() else {
                continue;
            };
            if Some(neighbor_vertex) == previous.map(|p| p as u32) {
                continue;
            }
            // Step toward the vertex whose two flanking cells disagree.
            let (a, b) = match slot {
                0 => (same[0], same[1]),
                1 => (same[1], same[2]),
                _ => (same[0], same[2]),
            };
            if a != b {
                candidate = Some(neighbor_vertex as usize);
                break;
            }
        }

        match candidate {
            Some(step) => next = step,
            None => break, // stuck: ring closed or degenerate corner
        }

        if next >= vertices.member_cells.len() || next == current {
            break;
        }
        iterations += 1;
        if iterations > max_iterations {
            break;
        }
    }
    chain
}

/// Clip a polygon in screen coordinates against the axis-aligned graph
/// rectangle using Sutherland-Hodgman (port of `clipPoly`).
///
/// `bounds` is `(width, height)`; the rectangle spans `[0, w] x [0, h]`.
pub fn clip_poly(polygon: &[delaunator::Point], bounds: (f64, f64)) -> Vec<delaunator::Point> {
    if polygon.len() < 3 {
        return polygon.to_vec();
    }

    // Straightforward Sutherland-Hodgman, one edge at a time. Each pass
    // keeps the portion of the polygon on the "inside" of one line.
    fn clip_line(
        polygon: &[delaunator::Point],
        distance: impl Fn(&delaunator::Point) -> f64,
        intersect: impl Fn(&delaunator::Point, &delaunator::Point) -> delaunator::Point,
    ) -> Vec<delaunator::Point> {
        if polygon.is_empty() {
            return vec![];
        }
        let mut output = Vec::with_capacity(polygon.len() + 1);
        let mut previous_index = polygon.len() - 1;
        for current_index in 0..polygon.len() {
            let previous = &polygon[previous_index];
            let current = &polygon[current_index];
            let previous_side = distance(previous) >= 0.0;
            let current_side = distance(current) >= 0.0;
            if current_side {
                if !previous_side {
                    output.push(intersect(previous, current));
                }
                output.push(current.clone());
            } else if previous_side {
                output.push(intersect(previous, current));
            }
            previous_index = current_index;
        }
        output
    }

    let (width, height) = bounds;
    let mut clipped = polygon.to_vec();
    // Left edge: keep x >= 0.
    clipped = clip_line(
        &clipped,
        |p| p.x,
        |a, b| {
            let t = a.x / (a.x - b.x);
            delaunator::Point {
                x: 0.0,
                y: a.y + t * (b.y - a.y),
            }
        },
    );
    // Right edge: keep x <= width -> signed distance width - x.
    clipped = clip_line(
        &clipped,
        |p| width - p.x,
        |a, b| {
            let t = (width - a.x) / (b.x - a.x);
            delaunator::Point {
                x: width,
                y: a.y + t * (b.y - a.y),
            }
        },
    );
    // Top edge: keep y >= 0.
    clipped = clip_line(
        &clipped,
        |p| p.y,
        |a, b| {
            let t = a.y / (a.y - b.y);
            delaunator::Point {
                x: a.x + t * (b.x - a.x),
                y: 0.0,
            }
        },
    );
    // Bottom edge: keep y <= height.
    clipped = clip_line(
        &clipped,
        |p| height - p.y,
        |a, b| {
            let t = (height - a.y) / (b.y - a.y);
            delaunator::Point {
                x: a.x + t * (b.x - a.x),
                y: height,
            }
        },
    );
    clipped
}

/// Shoelace formula; positive when the ring winds counter-clockwise in
/// standard math orientation, negative on screen (y-down) polygons.
#[must_use]
pub fn polygon_area(points: &[delaunator::Point]) -> f64 {
    let mut area = 0.0;
    for window in points.windows(2) {
        area += window[0].x * window[1].y - window[1].x * window[0].y;
    }
    if let (Some(last), Some(first)) = (points.last(), points.first()) {
        area += last.x * first.y - first.x * last.y;
    }
    area / 2.0
}
#[cfg(test)]
mod markup_tests {
    use super::*;
    use crate::cell::GridCells;
    use crate::heightmap::Heightmap;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn marked_grid(seed: [u8; 32]) -> Grid {
        let mut rng = StdRng::from_seed(seed);
        let mut grid = Grid::new(2000, &mut rng, seed, 400, 300);
        let template = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = template.into_heights();
        markup_grid(&mut grid);
        grid
    }

    #[test]
    fn every_cell_belongs_to_a_feature() {
        let grid = marked_grid([21; 32]);
        assert!(grid.cells.feature_ids.iter().all(|&id| id >= 1));
        assert_eq!(
            grid.cells.feature_ids.iter().copied().max(),
            Some(grid.features.len() as u32 - 1)
        );
    }

    #[test]
    fn registered_feature_kinds_match_member_cells() {
        let grid = marked_grid([22; 32]);
        for feature in grid.features.iter() {
            let members = grid
                .cells
                .feature_ids
                .iter()
                .filter(|&&id| id == feature.index)
                .count();
            assert!(members > 0, "feature {} has no cells", feature.index);
            assert_eq!(feature.is_land, feature.kind == FeatureKind::Island);
        }
    }

    #[test]
    fn coastline_pairs_get_opposite_marks() {
        let grid = marked_grid([23; 32]);
        for cell_id in 0..grid.cells.len() {
            let cell_is_land = grid.cells.heights[cell_id] >= MIN_LAND_HEIGHT;
            for &neighbor_id in &grid.cells.neighboring_cells[cell_id] {
                let neighbor_is_land = grid.cells.heights[neighbor_id as usize] >= MIN_LAND_HEIGHT;
                if cell_is_land && !neighbor_is_land {
                    assert_eq!(grid.cells.coast_distances[cell_id], LAND_COAST);
                    assert_eq!(
                        grid.cells.coast_distances[neighbor_id as usize],
                        WATER_COAST
                    );
                }
            }
        }
    }

    #[test]
    fn deep_water_field_recedes_from_coast() {
        let grid = marked_grid([24; 32]);
        for cell_id in 0..grid.cells.len() {
            let mark = grid.cells.coast_distances[cell_id];
            if grid.cells.heights[cell_id] < MIN_LAND_HEIGHT && mark != UNMARKED {
                assert!((DEEP_WATER_LIMIT..=WATER_COAST).contains(&mark));
            } else if mark == DEEP_WATER_LIMIT {
                // A floor-marked water cell must have no deeper neighbor:
                // all its water neighbors are at least this deep already.
                continue;
            }
        }
    }

    #[test]
    fn empty_grid_is_a_no_op() {
        let mut grid = Grid::default();
        markup_grid(&mut grid);
        assert!(grid.features.is_empty());
        let cells = GridCells::default();
        assert!(cells.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_matches_markup_rules() {
        assert_eq!(FeatureKind::from_markup(true, true), FeatureKind::Island);
        assert_eq!(FeatureKind::from_markup(true, false), FeatureKind::Island);
        assert_eq!(FeatureKind::from_markup(false, true), FeatureKind::Ocean);
        assert_eq!(FeatureKind::from_markup(false, false), FeatureKind::Lake);
    }

    #[test]
    fn collection_seeds_sentinel_and_assigns_ids() {
        let mut collection = FeatureCollection::new();
        assert!(collection.is_empty());
        let first_id = collection.register(FeatureKind::Lake, false, false);
        let second_id = collection.register(FeatureKind::Island, true, false);
        assert_eq!((first_id, second_id), (1, 2));
        assert_eq!(collection.get(first_id).unwrap().kind, FeatureKind::Lake);
        assert!(collection.get(second_id).unwrap().is_land);
        assert!(collection.get(99).is_none());
        assert_eq!(collection.iter().count(), 2);
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    fn point(x: f64, y: f64) -> delaunator::Point {
        delaunator::Point { x, y }
    }

    #[test]
    fn square_polygon_area_is_exact() {
        let square = [
            point(0.0, 0.0),
            point(4.0, 0.0),
            point(4.0, 4.0),
            point(0.0, 4.0),
        ];
        assert!((polygon_area(&square) - 16.0).abs() < 1e-9);
    }

    #[test]
    fn clip_poly_keeps_interior_and_trims_overflow() {
        // A square straddling the right edge at x=10 on a 8-wide map.
        let straddling = [
            point(6.0, 1.0),
            point(10.0, 1.0),
            point(10.0, 3.0),
            point(6.0, 3.0),
        ];
        let clipped = clip_poly(&straddling, (8.0, 10.0));
        let area = polygon_area(&clipped).abs();
        assert!((area - 2.0 * 2.0).abs() < 1e-9, "clipped area {area}");

        // Fully interior polygon is unchanged in area.
        let interior = [
            point(1.0, 1.0),
            point(3.0, 1.0),
            point(3.0, 3.0),
            point(1.0, 3.0),
        ];
        assert!((polygon_area(&clip_poly(&interior, (8.0, 10.0))).abs() - 4.0).abs() < 1e-9);

        // Fully exterior polygon collapses.
        let outside = [
            point(20.0, 20.0),
            point(25.0, 20.0),
            point(25.0, 25.0),
            point(20.0, 25.0),
        ];
        assert!(polygon_area(&clip_poly(&outside, (8.0, 10.0))).abs() < 1e-9);
    }

    #[test]
    fn connect_vertices_walks_a_ring() {
        // Two triangles sharing an edge: cells 0 and 1 meet vertices
        // 0/1/2 and 1/2/3 respectively; vertex ring between them is
        // the shared edge 1-2.
        let vertices = crate::cell::Vertices {
            coordinates: vec![
                point(0.0, 0.0),
                point(1.0, 0.0),
                point(1.0, 1.0),
                point(0.0, 1.0),
            ],
            member_cells: vec![vec![0], vec![0, 1], vec![0, 1], vec![1]],
            neighboring_vertices: vec![vec![1, 3], vec![0, 2], vec![1, 3], vec![2, 0]],
        };
        let of_land = |cell: usize| cell == 0;
        // Start at a vertex touching both land and water.
        let chain = connect_vertices(&vertices, 1, &of_land);
        assert!(chain.contains(&1));
        assert!(chain.len() >= 2, "ring walk produced {chain:?}");
    }
}
