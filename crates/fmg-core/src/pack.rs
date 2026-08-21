//! Refined map data (`pack`) produced by regraphing the coarse grid.
//!
//! The JavaScript build keeps two graphs: a *grid* of evenly spaced
//! Voronoi cells used for terrain synthesis, and a *pack* — a denser
//! regraph containing only coastal/land-relevant cells plus every
//! cultural entity. This module defines the pack's cell storage and
//! container; entity collections (cultures, states, burgs, ...) join in
//! Phase 1 as their generators land.

use delaunator::Point;

use crate::cell::Vertices;
use crate::modules::features::FeatureCollection;

/// Columns describing every cell of the refined pack graph (JS
/// `pack.cells`), named after the shorthand they replace.
#[derive(Default, Debug, Clone)]
pub struct PackCells {
    /// Identity column; `cell_indices[i] == i as u32` after regraph.
    pub cell_indices: Vec<u32>,
    /// Cell centroid coordinates (JS `p`).
    pub center_points: Vec<Point>,
    /// Coarse grid cell this pack cell descends from (JS `g`).
    pub grid_cell_indices: Vec<u32>,
    /// Neighboring pack cell ids sharing an edge (JS `c`).
    pub neighboring_cells: Vec<Vec<u32>>,
    /// Polygon corner vertex ids tracing the cell outline (JS `v`).
    pub corner_vertices: Vec<Vec<u32>>,
    /// Elevation inherited from the source grid cell, `0..=100` (JS `h`).
    pub heights: Vec<u8>,
    /// Polygon area clamped to `u16` range (JS `area`).
    pub polygon_areas: Vec<u16>,
    /// Coastline distance markup in `-2..=2` (JS `t`).
    pub coast_distances: Vec<i8>,
    /// Owning ocean/lake/island feature id (JS `f`).
    pub feature_ids: Vec<u32>,
    /// Harbor suitability: `-1` unusable, `1` fresh/saltwater haven
    /// availability tier (JS `harbor`); filled by burg placement.
    pub harbor_tiers: Vec<i8>,
    /// Direction index of the nearest haven neighbor (JS `haven`);
    /// filled by burg placement.
    pub haven_directions: Vec<u8>,
    /// Id of the burg settled on the cell, `0` when none (JS `burg`).
    pub burg_ids: Vec<u32>,
    /// Owning culture id (JS `culture`); filled by culture expansion.
    pub culture_ids: Vec<u32>,
    /// Owning state id, `-1` for neutral land (JS `state`).
    pub state_ids: Vec<i16>,
    /// Owning province id (JS `province`).
    pub province_ids: Vec<u32>,
    /// Owning religion id (JS `religion`).
    pub religion_ids: Vec<u32>,
    /// Biome id from the biome matrix lookup (JS `biome`).
    pub biome_ids: Vec<u8>,
    /// Rural population in inhabitants (JS `pop`).
    pub rural_population: Vec<f32>,
    /// River flux accumulated from precipitation (JS `fl`); filled by
    /// river generation.
    pub river_fluxes: Vec<u16>,
    /// Population-suitability score driving placement ranks (JS `s`).
    pub suitability_scores: Vec<f32>,
}

impl PackCells {
    /// Number of pack cells; per-cell columns share this length once built.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cell_indices.len()
    }

    /// True before the regraph step has populated the pack.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cell_indices.is_empty()
    }
}

/// The refined graph plus every generated entity collection.
///
/// Fields for cultures, states, burgs, provinces, religions, rivers,
/// markers, zones, and military units are appended in Phase 1 as their
/// types are ported; the cell storage is complete now.
#[derive(Default, Debug, Clone)]
pub struct Pack {
    /// Refined cell storage.
    pub cells: PackCells,
    /// Vertices of the refined Voronoi diagram.
    pub vertices: Vertices,
    /// Features discovered on the refined graph.
    pub features: FeatureCollection,
}

impl Pack {
    /// Empty pack, matching the JavaScript `pack = {}` reset.
    #[must_use]
    pub fn new() -> Self {
        Self {
            features: FeatureCollection::new(),
            ..Self::default()
        }
    }
}
