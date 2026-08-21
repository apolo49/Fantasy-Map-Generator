//! Structure-of-arrays storage for Voronoi cells and vertices.
//!
//! Mirrors the JavaScript typed-array bundle (`grid.cells` /
//! `grid.vertices`) with concrete column types instead of dynamically
//! sized arrays.

use delaunator::Point;

/// Columns describing every cell of a Voronoi diagram.
///
/// Field names carry the JavaScript shorthand they replace in their
/// doc comments so cross-referencing the original stays easy.
#[derive(Default, Debug, Clone)]
pub struct GridCells {
    /// Identity column; `cell_indices[i] == i as u32` after grid build.
    pub cell_indices: Vec<u32>,
    /// Neighboring cell ids sharing an edge (JS `c`).
    pub neighboring_cells: Vec<Vec<u32>>,
    /// Polygon corner vertex ids tracing the cell outline (JS `v`).
    pub corner_vertices: Vec<Vec<u32>>,
    /// Whether the cell touches the graph boundary rectangle (JS `b`).
    pub border_flags: Vec<bool>,
    /// Elevation in `0..=100`; values below 20 are water (JS `h`).
    /// Filled by [`Heightmap`](crate::heightmap::Heightmap) generation.
    pub heights: Vec<u8>,
    /// Coastline distance markup in `-2..=2` (JS `t`); filled when
    /// features are marked up in Phase 1.
    pub coast_distances: Vec<i8>,
    /// Id of the ocean/lake/island feature owning the cell (JS `f`);
    /// filled together with [`Self::coast_distances`].
    pub feature_ids: Vec<u32>,
    /// Surface temperature in degrees Celsius (JS `temp`); filled by
    /// the temperature pipeline step in Phase 1.
    pub temperatures_celsius: Vec<f32>,
    /// Precipitation level (JS `prec`); filled by the precipitation
    /// pipeline step in Phase 1.
    pub precipitation_levels: Vec<f32>,
}

impl GridCells {
    /// Number of cells; all per-cell columns share this length once built.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cell_indices.len()
    }

    /// True before the diagram has been constructed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cell_indices.is_empty()
    }
}

/// Columns describing the corners where three or more cells meet.
#[derive(Default, Debug, Clone)]
pub struct Vertices {
    /// Circumcenter coordinate of each Delaunay triangle (a Voronoi corner).
    pub coordinates: Vec<Point>,
    /// Ids of the cells that meet at this vertex (JS `vertices.cells`).
    pub member_cells: Vec<Vec<u32>>,
    /// Vertices connected to this one across a shared Voronoi edge.
    pub neighboring_vertices: Vec<Vec<u32>>,
}
