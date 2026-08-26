//! Regraph: build the refined pack graph from the coarse grid.
//!
//! Port of `main.js reGraph()`. The pack keeps every land cell plus a
//! thinned sample of open water, adds midpoint densification cells
//! along coastlines, and runs a fresh Voronoi decomposition over the
//! resulting points using the coarse grid's boundary ring.

use delaunator::Point;

use crate::graph::Grid;
use crate::modules::features::{DEEP_WATER, FeatureKind, LAND_COAST, WATER_COAST};
use crate::modules::voronoi::Voronoi;
use crate::pack::{Pack, PackCells};

/// Build the refined pack graph from a marked-up coarse grid.
///
/// # Arguments
///
/// * `grid` - Coarse grid with heights, coast distances, and features
///   already generated (see [`crate::modules::features::markup_grid`])
#[must_use]
pub fn regraph(grid: &Grid) -> Pack {
    let spacing_squared = grid.spacing() * grid.spacing();
    let mut points: Vec<Point> = Vec::new();
    let mut grid_references: Vec<u32> = Vec::new();
    let mut heights: Vec<u8> = Vec::new();

    let is_lake = |feature_id: u32| -> bool {
        grid.features
            .get(feature_id)
            .is_some_and(|f| f.kind == FeatureKind::Lake)
    };

    for grid_cell in 0..grid.cells.len() {
        let height = grid.cells.heights[grid_cell];
        let coast_distance = grid.cells.coast_distances[grid_cell];
        let is_land = height >= crate::pipeline::SEA_LEVEL;

        // Keep all land plus coastal/deep-marked water; skip anything
        // else (unmarked water should not exist after markup).
        if !is_land && coast_distance != WATER_COAST && coast_distance != DEEP_WATER {
            continue;
        }
        // Thin out deep water: every fourth cell is dropped entirely,
        // and lake interiors vanish so lakes shrink to their shores.
        if coast_distance == DEEP_WATER
            && (grid_cell % 4 == 0 || is_lake(grid.cells.feature_ids[grid_cell]))
        {
            continue;
        }

        let Some(point) = grid.points.get(grid_cell) else {
            continue;
        };
        points.push(point.clone());
        grid_references.push(grid_cell as u32);
        heights.push(height);

        // Coastal cells densify: add midpoints toward same-type
        // neighbors so shorelines resolve at pack resolution.
        if coast_distance != LAND_COAST && coast_distance != WATER_COAST {
            continue;
        }
        if grid.cells.border_flags[grid_cell] {
            continue;
        }
        for &neighbor_id in &grid.cells.neighboring_cells[grid_cell] {
            let neighbor = neighbor_id as usize;
            if grid_cell > neighbor {
                continue; // each pair handled once, from its lower id
            }
            if grid.cells.coast_distances[neighbor] != coast_distance {
                continue;
            }
            let Some(neighbor_point) = grid.points.get(neighbor) else {
                continue;
            };
            let dx = point.x - neighbor_point.x;
            let dy = point.y - neighbor_point.y;
            if dx * dx + dy * dy < spacing_squared {
                continue; // too close to keep both
            }
            // One-decimal rounding matches the JavaScript midpoint.
            let midpoint_x =
                crate::utils::number_utils::round_to((point.x + neighbor_point.x) / 2.0, 1);
            let midpoint_y =
                crate::utils::number_utils::round_to((point.y + neighbor_point.y) / 2.0, 1);
            points.push(Point {
                x: midpoint_x,
                y: midpoint_y,
            });
            grid_references.push(grid_cell as u32);
            heights.push(height);
        }
    }

    build_pack_voronoi(grid, points, grid_references, heights)
}

/// Triangulate the densified points together with the grid's boundary
/// ring, then assemble the pack graph.
fn build_pack_voronoi(
    grid: &Grid,
    points: Vec<Point>,
    grid_references: Vec<u32>,
    heights: Vec<u8>,
) -> Pack {
    let interior_count = points.len();

    let mut all_points = Vec::with_capacity(interior_count + grid.boundary.len());
    all_points.extend_from_slice(&points);
    all_points.extend_from_slice(&grid.boundary);

    let delaunay = delaunator::triangulate(&all_points);
    let voronoi = Voronoi::new(delaunay, all_points, interior_count);

    // Compute shoelace areas from corner vertex polygons before moving
    // ownership of corner_vertices into the PackCells struct.
    let polygon_areas: Vec<u16> = (0..interior_count)
        .map(|cell_id| {
            let vertices = &voronoi.cells.corner_vertices[cell_id];
            let n = vertices.len();
            let mut area = 0.0_f64;
            for i in 0..n {
                let vi = vertices[i] as usize;
                let vj = vertices[(i + 1) % n] as usize;
                if let (Some(a), Some(b)) = (
                    voronoi.vertices.coordinates.get(vi),
                    voronoi.vertices.coordinates.get(vj),
                ) {
                    area += a.x * b.y - b.x * a.y;
                }
            }
            ((area / 2.0).abs().min(f64::from(u16::MAX))) as u16
        })
        .collect();

    let cells = PackCells {
        cell_indices: (0..interior_count as u32).collect(),
        center_points: points.clone(),
        grid_cell_indices: grid_references,
        neighboring_cells: voronoi.cells.neighboring_cells,
        corner_vertices: voronoi.cells.corner_vertices,
        border_flags: voronoi.cells.border_flags,
        heights,
        polygon_areas,
        ..PackCells::default()
    };

    Pack {
        cells,
        vertices: voronoi.vertices,
        features: crate::modules::features::FeatureCollection::new(),
        rivers: Vec::new(),
        north_pole_index: grid.north_pole_index.filter(|&i| i < interior_count),
        south_pole_index: grid.south_pole_index.filter(|&i| i < interior_count),
        cultures: Vec::new(),
        burgs: Vec::new(),
        states: Vec::new(),
        religions: Vec::new(),
        provinces: Vec::new(),
        routes: Vec::new(),
        notes: Vec::new(),
        military: Vec::new(),
        markers: Vec::new(),
        zones: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heightmap::Heightmap;
    use crate::modules::features::markup_grid;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn regraphed(seed: [u8; 32]) -> (Pack, usize) {
        let mut rng = StdRng::seed_from_u64(u64::from_le_bytes(seed[..8].try_into().unwrap()));
        let mut grid = Grid::new(6000, &mut rng, seed, 400, 300);
        let heights = Heightmap::new(&grid, "continents", 400, 300, &mut rng);
        grid.cells.heights = heights.into_heights();
        markup_grid(&mut grid);
        let grid_cells = grid.cells.len();
        (regraph(&grid), grid_cells)
    }

    #[test]
    fn pack_is_smaller_than_grid_and_nonempty() {
        let (pack, grid_cells) = regraphed([81; 32]);
        assert!(!pack.cells.is_empty());
        // Deep-water thinning plus lake-interior removal shrink the set
        // below the full grid cell count.
        assert!(pack.cells.len() < grid_cells);
    }

    #[test]
    fn every_pack_cell_links_to_a_valid_grid_cell() {
        let (pack, grid_cells) = regraphed([82; 32]);
        for (&grid_ref, &height) in pack.cells.grid_cell_indices.iter().zip(&pack.cells.heights) {
            assert!((grid_ref as usize) < grid_cells);
            let _ = height;
        }
    }

    #[test]
    fn pack_columns_share_lengths() {
        let (pack, _) = regraphed([83; 32]);
        let n = pack.cells.len();
        assert_eq!(pack.cells.center_points.len(), n);
        assert_eq!(pack.cells.grid_cell_indices.len(), n);
        assert_eq!(pack.cells.heights.len(), n);
        assert_eq!(pack.cells.neighboring_cells.len(), n);
        assert_eq!(pack.cells.corner_vertices.len(), n);
    }

    #[test]
    fn land_cells_survive_regraph() {
        let (pack, _) = regraphed([84; 32]);
        let land = pack
            .cells
            .heights
            .iter()
            .filter(|&&h| h >= crate::pipeline::SEA_LEVEL)
            .count();
        assert!(land > 0, "regraph dropped all land");
    }
}
