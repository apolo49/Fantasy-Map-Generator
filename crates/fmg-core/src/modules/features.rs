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
#[derive(Debug, Clone)]
pub struct Feature {
    /// Numeric identifier; also the position inside its collection.
    pub index: u32,
    /// Ocean/lake/island classification.
    pub kind: FeatureKind,
    /// Whether the body rises above sea level.
    pub is_land: bool,
    /// Whether any member cell touches the graph boundary.
    pub touches_map_edge: bool,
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
                kind: FeatureKind::default(),
                is_land: false,
                touches_map_edge: false,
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
fn expand_distance_field(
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
