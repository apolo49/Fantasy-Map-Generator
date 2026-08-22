//! Coarse generation grid (port of `utils/graphUtils.js`).
//!
//! The grid is the evenly spaced, jittered point lattice on which the
//! heightmap is synthesized. After terrain generation a denser *pack*
//! graph is derived from the surviving cells (see [`crate::pack`]).

use delaunator::Point;
use log::{debug, info};
use rand::{Rng, rngs::StdRng};

use crate::{
    cell::{GridCells, Vertices},
    modules::features::FeatureCollection,
    modules::voronoi::Voronoi,
};

/// Jittered square lattice of seed points and its Voronoi diagram.
#[derive(Default, Debug, Clone)]
pub struct Grid {
    /// Distance between unjittered lattice rows/columns.
    spacing: f64,
    /// Requested cell count driving [`Self::spacing`].
    cells_desired: u32,
    /// Points ringing the map used to clip edge cells.
    pub boundary: Vec<Point>,
    /// Interior cell seed points, row-major from top-left.
    pub points: Vec<Point>,
    /// Lattice columns implied by spacing (JS `cellsX`).
    cells_x: u32,
    /// Lattice rows implied by spacing (JS `cellsY`).
    cells_y: u32,
    /// Per-cell adjacency and attribute columns.
    pub cells: GridCells,
    /// Voronoi corner table for [`Self::cells`].
    pub vertices: Vertices,
    /// Entropy the grid was generated from.
    seed_bytes: [u8; 32],
    /// Ocean/lake/island registry; populated by feature markup.
    pub features: FeatureCollection,
    /// Monthly climate fields; filled by the climate simulation stage.
    pub climate: crate::climate::Climate,
    /// Edge wrapping and polar convergence configuration.
    pub edge_policy: crate::edge_policy::EdgePolicy,
    /// Canvas width in map units (stored for wrap-aware distance calls).
    pub graph_width: u32,
    /// Canvas height in map units.
    pub graph_height: u32,
    /// Index of the dedicated north pole cell when active.
    pub north_pole_index: Option<usize>,
    /// Index of the dedicated south pole cell when active.
    pub south_pole_index: Option<usize>,
}

impl Grid {
    /// Decide whether an existing grid is still usable for a new map.
    ///
    /// Mirrors the JavaScript `shouldRegenerateGrid`: reuse only when
    /// seed, requested cell count, and derived lattice geometry all match.
    #[must_use]
    pub fn should_regenerate_grid(
        grid: Option<&Grid>,
        expected_seed_bytes: [u8; 32],
        desired_cells: u32,
        graph_width: u32,
        graph_height: u32,
    ) -> bool {
        let Some(existing_grid) = grid else {
            return true;
        };
        // An all-zero seed is the "no expectation" sentinel (see App::set_seed).
        if expected_seed_bytes != [0; 32] && expected_seed_bytes != existing_grid.seed_bytes {
            return true;
        }
        if desired_cells != existing_grid.cells_desired {
            return true;
        }

        let (new_spacing, new_cells_x, new_cells_y) =
            Self::lattice_geometry(graph_width, graph_height, desired_cells);
        existing_grid.spacing != new_spacing
            || existing_grid.cells_x != new_cells_x
            || existing_grid.cells_y != new_cells_y
    }

    /// Spacing and lattice dimensions for a canvas size and cell target.
    fn lattice_geometry(
        graph_width: u32,
        graph_height: u32,
        desired_cells: u32,
    ) -> (f64, u32, u32) {
        let spacing = ((f64::from(graph_width * graph_height) / f64::from(desired_cells)).sqrt()
            * 100.)
            .round()
            / 100.;
        let cells_x = ((f64::from(graph_width) + 0.5 * spacing - 1e-10) / spacing).floor() as u32;
        let cells_y = ((f64::from(graph_height) + 0.5 * spacing - 1e-10) / spacing).floor() as u32;
        (spacing, cells_x, cells_y)
    }

    /// Generate a fresh grid: place jittered points, then triangulate.
    pub fn new(
        desired_cell_count: u32,
        rng: &mut StdRng,
        seed_bytes: [u8; 32],
        graph_width: u32,
        graph_height: u32,
    ) -> Grid {
        let mut grid = Grid {
            graph_width,
            graph_height,
            ..Grid::default()
        };
        grid.place_points(desired_cell_count, rng, graph_width, graph_height);
        // Insert pole cells into the point set; they participate in
        // heightmap, climate, and feature passes like ordinary cells.
        if grid.edge_policy.north_pole {
            let min_y = grid
                .points
                .iter()
                .map(|p| p.y)
                .fold(f64::INFINITY, f64::min);
            grid.points.push(Point {
                x: f64::from(graph_width) / 2.0,
                y: min_y - grid.spacing * 1.5,
            });
            grid.north_pole_index = Some(grid.points.len() - 1);
        }
        if grid.edge_policy.south_pole {
            let max_y = grid
                .points
                .iter()
                .map(|p| p.y)
                .fold(f64::NEG_INFINITY, f64::max);
            grid.points.push(Point {
                x: f64::from(graph_width) / 2.0,
                y: max_y + grid.spacing * 1.5,
            });
            grid.south_pole_index = Some(grid.points.len() - 1);
        }
        grid.calculate_voronoi();
        grid.seed_bytes = seed_bytes;
        grid.features = FeatureCollection::new();
        grid
    }

    /// Create a wrapped grid with an explicit edge policy.
    ///
    /// Calls [`Self::new`] then re-runs Voronoi with the given policy,
    /// enabling ghost-point seam bridging and pole cell adjacency.
    pub fn with_edge_policy(
        desired_cell_count: u32,
        rng: &mut StdRng,
        seed_bytes: [u8; 32],
        graph_width: u32,
        graph_height: u32,
        policy: crate::edge_policy::EdgePolicy,
    ) -> Grid {
        let mut grid = Self::new(
            desired_cell_count,
            rng,
            seed_bytes,
            graph_width,
            graph_height,
        );
        grid.edge_policy = policy;
        grid.calculate_voronoi();
        grid
    }

    /// Index of the lattice cell containing `(x, y)`.
    ///
    /// Row-major, matching the JavaScript `findGridCell`; coordinates
    /// beyond the map clamp into the last row/column.
    #[must_use]
    pub fn find_grid_cell(&self, x: f64, y: f64) -> usize {
        let column = (x / self.spacing).min(f64::from(self.cells_x - 1)).floor();
        let row = (y / self.spacing).min(f64::from(self.cells_y - 1)).floor();
        (row * f64::from(self.cells_x) + column) as usize
    }

    /// Place the jittered point lattice and record lattice geometry.
    fn place_points(
        &mut self,
        desired_cell_count: u32,
        rng: &mut StdRng,
        graph_width: u32,
        graph_height: u32,
    ) {
        debug!(
            "Placing points for {desired_cell_count} desired cells on {graph_width}x{graph_height}"
        );
        self.cells_desired = desired_cell_count;

        let (spacing, cells_x, cells_y) =
            Self::lattice_geometry(graph_width, graph_height, desired_cell_count);
        self.spacing = spacing;
        self.cells_x = cells_x;
        self.cells_y = cells_y;
        debug!("Lattice spacing {spacing:.4}, dimensions {cells_x}x{cells_y}");
        self.boundary = self.boundary_points(graph_width, graph_height);
        debug!("Boundary ring: {} points", self.boundary.len());
        self.points = self.jittered_lattice(graph_width, graph_height, rng);
        info!("Placed {} jittered seed points", self.points.len());
    }

    /// Ring the map with points one spacing outside each edge so border
    /// cells clip against something instead of extending infinitely.
    fn boundary_points(&self, graph_width: u32, graph_height: u32) -> Vec<Point> {
        let offset = (-self.spacing).round();
        let boundary_spacing = self.spacing * 2.0;
        let width = f64::from(graph_width) + offset * 2.0;
        let height = f64::from(graph_height) + offset * 2.0;
        let columns = (width / boundary_spacing).ceil() - 1.0;
        let rows = (height / boundary_spacing).ceil() - 1.0;
        let mut points = Vec::new();

        let mut column = 0.5;
        while column < columns {
            let x = (width * column / columns + offset).ceil();
            points.push(Point { x, y: offset });
            points.push(Point {
                x,
                y: height + offset,
            });
            column += 1.0;
        }

        let mut row = 0.5;
        while row < rows {
            let y = (height * row / rows + offset).ceil();
            points.push(Point { x: offset, y });
            points.push(Point {
                x: width + offset,
                y,
            });
            row += 1.0;
        }

        points
    }

    /// Offset one lattice point by a uniform random displacement.
    fn jitter(rng: &mut StdRng, max_offset: f64) -> f64 {
        rng.random::<f64>() * max_offset * 2.0 - max_offset
    }

    /// Walk the square lattice, randomizing each node within 90% of a
    /// half-spacing radius (JS `getJitteredGrid`).
    fn jittered_lattice(
        &self,
        graph_width: u32,
        graph_height: u32,
        rng: &mut StdRng,
    ) -> Vec<Point> {
        let radius = self.spacing / 2.0;
        let max_offset = radius * 0.9;
        let mut points = Vec::new();

        let mut y = radius;
        while y < f64::from(graph_height) {
            let mut x = radius;
            while x < f64::from(graph_width) {
                let x_jittered = (x + Self::jitter(rng, max_offset)).min(f64::from(graph_width));
                let y_jittered = (y + Self::jitter(rng, max_offset)).min(f64::from(graph_height));
                points.push(Point {
                    x: x_jittered,
                    y: y_jittered,
                });
                x += self.spacing;
            }
            y += self.spacing;
        }

        points
    }

    /// Duplicate seam-region points shifted by ±width for periodic
    /// Delaunay triangulation.
    fn expand_ghost_points(all_points: &mut Vec<Point>, width: f64, margin: f64) {
        let original_count = all_points.len();
        for i in 0..original_count {
            let p = all_points[i].clone();
            if p.x < margin {
                all_points.push(Point {
                    x: p.x + width,
                    y: p.y,
                });
            }
            if p.x > width - margin {
                all_points.push(Point {
                    x: p.x - width,
                    y: p.y,
                });
            }
        }
    }

    /// Triangulate every point, applying edge policy for wrapping and
    /// pole cells, then extract the dual Voronoi diagram.
    fn calculate_voronoi(&mut self) {
        let wrap_x = self.edge_policy.wrap_x;
        let has_north_pole = self.edge_policy.north_pole;
        let has_south_pole = self.edge_policy.south_pole;

        // Build the triangulation input based on edge policy.
        let mut all_points = Vec::with_capacity(self.points.len() + self.boundary.len());
        all_points.extend_from_slice(&self.points);

        // Pole cells replace top/bottom boundary rings.
        if has_north_pole {
            let min_y = self
                .points
                .iter()
                .map(|p| p.y)
                .fold(f64::INFINITY, f64::min);
            all_points.push(Point {
                x: f64::from(self.graph_width) / 2.0,
                y: min_y - self.spacing * 1.5,
            });
        } else {
            let boundary_top: Vec<Point> = self
                .boundary
                .iter()
                .filter(|p| p.y < 0.0)
                .cloned()
                .collect();
            all_points.extend(boundary_top);
        }

        if has_south_pole {
            let max_y = self
                .points
                .iter()
                .map(|p| p.y)
                .fold(f64::NEG_INFINITY, f64::max);
            all_points.push(Point {
                x: f64::from(self.graph_width) / 2.0,
                y: max_y + self.spacing * 1.5,
            });
        } else {
            let boundary_bottom: Vec<Point> = self
                .boundary
                .iter()
                .filter(|p| p.y >= f64::from(self.graph_height))
                .cloned()
                .collect();
            all_points.extend(boundary_bottom);
        }

        // Left/right edges: ghost points when wrapping, ring when flat.
        if !wrap_x {
            let boundary_left_right: Vec<Point> = self
                .boundary
                .iter()
                .filter(|p| p.x < 0.0 || p.x > f64::from(self.graph_width))
                .cloned()
                .collect();
            all_points.extend(boundary_left_right);
        } else {
            Self::expand_ghost_points(
                &mut all_points,
                f64::from(self.graph_width),
                self.spacing * 2.0,
            );
        }

        info!(
            "Triangulating {} points ({} seeds + {} policy extras)...",
            all_points.len(),
            self.points.len(),
            all_points.len() - self.points.len()
        );
        let triangulation_start = std::time::Instant::now();
        let delaunay = delaunator::triangulate(&all_points);
        debug!(
            "Delaunay triangulation done in {:.2?}: {} triangles",
            triangulation_start.elapsed(),
            delaunay.triangles.len() / 3
        );

        let voronoi_start = std::time::Instant::now();
        info!("Building Voronoi cells and vertices...");
        let voronoi = Voronoi::new(delaunay, all_points, self.points.len());
        debug!(
            "Voronoi construction done in {:.2?}",
            voronoi_start.elapsed()
        );

        let interior_count = self.points.len();
        self.cells = voronoi.cells;
        self.cells.cell_indices = (0..interior_count as u32).collect();
        self.vertices = voronoi.vertices;
    }

    /// Seed bytes this grid was generated with.
    #[must_use]
    pub fn seed_bytes(&self) -> [u8; 32] {
        self.seed_bytes
    }

    /// Lattice spacing between unjittered rows/columns.
    #[must_use]
    pub fn spacing(&self) -> f64 {
        self.spacing
    }

    /// Lattice column count (JS `cellsX`).
    #[must_use]
    pub fn cells_x(&self) -> u32 {
        self.cells_x
    }

    /// Lattice row count (JS `cellsY`).
    #[must_use]
    pub fn cells_y(&self) -> u32 {
        self.cells_y
    }

    /// Requested cell count that shaped the lattice.
    #[must_use]
    pub fn cells_desired(&self) -> u32 {
        self.cells_desired
    }

    /// Canvas width in map units.
    #[must_use]
    pub fn graph_width(&self) -> u32 {
        self.graph_width
    }

    /// Canvas height in map units.
    #[must_use]
    pub fn graph_height(&self) -> u32 {
        self.graph_height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;
    const DESIRED_CELLS: u32 = 500;

    fn test_grid() -> Grid {
        let mut rng = StdRng::from_seed([11; 32]);
        Grid::new(DESIRED_CELLS, &mut rng, [22; 32], WIDTH, HEIGHT)
    }

    #[test]
    fn cell_columns_match_point_population() {
        let grid = test_grid();
        assert_eq!(grid.cells.len(), grid.points.len());
        assert_eq!(grid.cells.cell_indices.len(), grid.points.len());
        assert_eq!(
            grid.cells.cell_indices.last(),
            Some(&(grid.points.len() as u32 - 1))
        );
    }

    #[test]
    fn identity_column_is_sequential() {
        let grid = test_grid();
        for (index, stored_index) in grid.cells.cell_indices.iter().enumerate() {
            assert_eq!(*stored_index, index as u32);
        }
    }

    #[test]
    fn adjacency_columns_are_clean() {
        use std::collections::HashSet;

        let grid = test_grid();
        for cell_id in 0..grid.cells.len() {
            let neighbors = &grid.cells.neighboring_cells[cell_id];
            // No self-loops, duplicates, or references past the interior.
            // Note: full reciprocity is NOT asserted because cells near
            // the boundary ring keep truncated neighbor fans — the same
            // behavior the JavaScript generator exhibits and tolerates.
            assert!(!neighbors.contains(&(cell_id as u32)));
            assert_eq!(
                neighbors.iter().copied().collect::<HashSet<u32>>().len(),
                neighbors.len()
            );
            assert!(neighbors.iter().all(|&n| (n as usize) < grid.cells.len()));
        }
    }

    #[test]
    fn every_cell_has_vertices_and_coordinates() {
        let grid = test_grid();
        for cell_id in 0..grid.cells.len() {
            assert!(
                !grid.cells.corner_vertices[cell_id].is_empty(),
                "cell {cell_id} has no polygon"
            );
        }
        assert_eq!(
            grid.vertices.coordinates.len(),
            grid.vertices.member_cells.len()
        );
        assert!(
            grid.vertices
                .coordinates
                .iter()
                .all(|point| point.x != 0.0 || point.y != 0.0)
        );
    }

    #[test]
    fn find_grid_cell_stays_in_bounds() {
        let grid = test_grid();
        let lattice_size = (grid.cells_x() * grid.cells_y()) as usize;

        // In-bounds queries land on plausible indices.
        let center = grid.find_grid_cell(f64::from(WIDTH) / 2.0, f64::from(HEIGHT) / 2.0);
        assert!(center < lattice_size, "{center} >= {lattice_size}");

        // Out-of-range coordinates clamp into the bottom-right cell.
        assert_eq!(grid.find_grid_cell(-100.0, -100.0), 0);
        assert_eq!(grid.find_grid_cell(1e9, 1e9), lattice_size - 1);
    }

    #[test]
    fn regenerate_decision_tracks_seed_and_geometry() {
        let grid = test_grid();
        assert!(!Grid::should_regenerate_grid(
            Some(&grid),
            [22; 32],
            DESIRED_CELLS,
            WIDTH,
            HEIGHT
        ));
        assert!(Grid::should_regenerate_grid(
            Some(&grid),
            [99; 32],
            DESIRED_CELLS,
            WIDTH,
            HEIGHT
        ));
        assert!(Grid::should_regenerate_grid(
            Some(&grid),
            [22; 32],
            DESIRED_CELLS + 1,
            WIDTH,
            HEIGHT
        ));
        assert!(Grid::should_regenerate_grid(
            None,
            [22; 32],
            DESIRED_CELLS,
            WIDTH,
            HEIGHT
        ));
    }
}
