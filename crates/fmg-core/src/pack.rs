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
    /// Whether the cell touches the pack boundary rectangle.
    pub border_flags: Vec<bool>,
    /// Cell id of the nearest water neighbor for coastal land; `0`
    /// when the cell is not coastal or has no haven (JS `haven`).
    pub haven_cells: Vec<u32>,
    /// Number of water neighbors for a coastal cell (JS `harbor`);
    /// `1` marks a safe harbor, higher counts are open coast.
    pub water_neighbor_counts: Vec<u8>,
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
    /// river generation. `f32` diverges from JS's Uint16 to avoid
    /// silent wraparound on large maps.
    pub river_fluxes: Vec<f32>,
    /// Id of the river flowing through the cell, `0` when none (JS `r`).
    pub river_ids: Vec<u32>,
    /// Flux arriving via confluences at this cell (JS `conf`).
    pub confluence_fluxes: Vec<f32>,
    /// Population-suitability score driving placement ranks (JS `s`).
    pub suitability_scores: Vec<f32>,

    /// Whether a road passes through the cell (JS `cells.road`); set by the
    /// routes generator, consumed by markers and pathfinding.
    pub road_flags: Vec<bool>,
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
#[derive(Default, Debug, Clone)]
pub struct Pack {
    /// Refined cell storage.
    pub cells: PackCells,
    /// Vertices of the refined Voronoi diagram.
    pub vertices: Vertices,
    /// Features discovered on the refined graph.
    pub features: FeatureCollection,
    /// Rivers flowing through the pack, ordered by id (1-based; slot
    /// alignment via [`River::index`]).
    pub rivers: Vec<River>,
    /// Index of the dedicated north pole cell when active.
    pub north_pole_index: Option<usize>,
    /// Index of the dedicated south pole cell when active.
    pub south_pole_index: Option<usize>,
    /// Cultural groups.
    pub cultures: Vec<crate::entities::Culture>,
    /// Settlements.
    pub burgs: Vec<crate::entities::Burg>,
    /// Political territories.
    pub states: Vec<crate::entities::State>,
    /// Religious organisations.
    pub religions: Vec<crate::entities::Religion>,
    /// Administrative subdivisions.
    pub provinces: Vec<crate::entities::Province>,

    /// Land/sea routes between settlements (JS `pack.routes`).
    pub routes: Vec<crate::entities::Route>,

    /// Legend notes keyed by element ids (JS `pack.notes`).
    pub notes: Vec<crate::entities::Note>,
    /// Military formations.
    pub military: Vec<crate::entities::Regiment>,
    /// Point-of-interest markers.
    pub markers: Vec<crate::entities::Marker>,
    /// Climate/biome overlay zones.
    pub zones: Vec<crate::entities::Zone>,
}

/// One named river system: source-to-mouth cell chain plus geometry.
#[derive(Debug, Clone, Default)]
pub struct River {
    /// Numeric identifier; position inside [`Pack::rivers`].
    pub index: u32,
    /// First (highest) cell of the main stem.
    pub source_cell: u32,
    /// Last land cell before the river reaches water or the map edge.
    pub mouth_cell: u32,
    /// Water discharge at the mouth, in model flux units.
    pub discharge: f32,
    /// Approximate polyline length in map units.
    pub length: f64,
    /// Mouth width in kilometres derived from discharge.
    pub width_km: f64,
    /// Width scaling applied by `define_rivers` (main stem vs tributary).
    pub width_factor: f64,
    /// Width at the source before accumulation.
    pub source_width: f64,
    /// Id of the parent river this one joins, `0` when none.
    pub parent_index: u32,
    /// Main-stem cells from source to mouth (`-1` sentinel means off-map).
    pub cells: Vec<i32>,
    /// Meandered polyline points `(x, y, flux)` used for rendering and
    /// length measurement.
    pub points: Vec<(f64, f64, f32)>,
    /// Display name from the mouth culture (JS `specify`); empty until then.
    pub name: String,
    /// Type noun from the JS `riverTypes` tables (`"River"`, `"Creek"`,
    /// `"Fork"`, `"Branch"` etc.).
    pub river_type: String,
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
