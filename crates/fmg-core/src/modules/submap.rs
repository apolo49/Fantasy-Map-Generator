//! Submap resampling (port of `modules/submap.js`, headless form).
//!
//! A submap is an affine crop+zoom of generation space: local coordinates
//! map back to parent coordinates via `inverse(p) = p/scale + origin`
//! (JS `ui/submap-tool.js`). Terrain is sampled from the parent pack's
//! nearest cells — heights and monthly climate fields are copied verbatim
//! (JS copies temp/prec; we copy every climate field) — optionally smoothed,
//! then hydrology reruns while the cultural layer is *ported* rather than
//! regenerated: cultures/states/religions/provinces/military/markers keep
//! their identity; routes and zones regenerate.
//!
//! The parent seed is inherited by convention: callers reuse the parent's
//! seed when driving downstream RNG.

use crate::graph::Grid;
use crate::modules::features;
use crate::pack::Pack;
use delaunator::Point;
use rand::rngs::StdRng;

const SEA_LEVEL: u8 = 20;

/// Affine submap window: parent-space origin and zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmapRect {
    /// Parent-space left edge of the crop.
    pub x0: f64,
    /// Parent-space top edge of the crop.
    pub y0: f64,
    /// Zoom factor; local span = parent span / scale.
    pub scale: f64,
    /// Desired coarse cell count for the new grid.
    pub desired_cells: u32,
    /// Run the land-preserving height smoothing pass (JS smoothHeightMap).
    pub smooth_heightmap: bool,
    /// Multiplier applied to ported burg populations (JS population scale).
    pub population_scale: f64,
}

/// Uniform-grid spatial index over 2-D points (replaces d3 quadtree).
pub struct CellIndex {
    points: Vec<Point>,
    inv_cell: f64,
    width: f64,
    height: f64,
    buckets: Vec<Vec<u32>>,
}

impl CellIndex {
    /// Build with roughly one point per bucket.
    #[must_use]
    pub fn build(points: &[Point]) -> Self {
        let points = points.to_vec();
        let (mut max_x, mut max_y) = (0.0_f64, 0.0_f64);
        for p in &points {
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        let side = ((points.len() as f64).sqrt().max(1.0)).recip();
        let inv_cell = side.max(f64::EPSILON);
        let width = (max_x * inv_cell).ceil() as usize + 1;
        let height = (max_y * inv_cell).ceil() as usize + 1;
        let mut buckets = vec![Vec::new(); width * height];
        for (id, p) in points.iter().enumerate() {
            let bx = (p.x * inv_cell) as usize % width;
            let by = (p.y * inv_cell) as usize % height;
            buckets[by * width + bx].push(id as u32);
        }
        Self {
            points,
            inv_cell,
            width: width as f64,
            height: height as f64,
            buckets,
        }
    }

    /// Nearest point id to `(x, y)` (brute force within the owning bucket
    /// plus its ring; falls back to full scan for sparse maps).
    #[must_use]
    pub fn nearest(&self, x: f64, y: f64) -> Option<u32> {
        if self.points.is_empty() {
            return None;
        }
        let bx = ((x * self.inv_cell) as usize).min(self.width as usize - 1);
        let by = ((y * self.inv_cell) as usize).min(self.height as usize - 1);
        let mut best: Option<(u32, f64)> = None;
        macro_rules! consider {
            ($id:expr) => {{
                let p = &self.points[$id as usize];
                let d = (p.x - x) * (p.x - x) + (p.y - y) * (p.y - y);
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some(($id, d));
                }
            }};
        }
        for ring in 0..3usize {
            for dy in -(ring as isize)..=(ring as isize) {
                for dx in -(ring as isize)..=(ring as isize) {
                    if ring > 0 && dx.abs() != ring as isize && dy.abs() != ring as isize {
                        continue; // ring interior handled on earlier passes
                    }
                    let cx = bx as isize + dx;
                    let cy = by as isize + dy;
                    if cx < 0 || cy < 0 || cx >= self.width as isize || cy >= self.height as isize {
                        continue;
                    }
                    for &id in &self.buckets[cy as usize * self.width as usize + cx as usize] {
                        consider!(id);
                    }
                }
            }
            if best.is_some() && ring >= 1 {
                break;
            }
        }
        if best.is_none() {
            for id in 0..self.points.len() as u32 {
                consider!(id);
            }
        }
        best.map(|(id, _)| id)
    }
}

/// Map a local submap point back to parent coordinates (JS `inverse`).
#[must_use]
pub fn inverse(rect: &SubmapRect, x: f64, y: f64) -> (f64, f64) {
    (x / rect.scale + rect.x0, y / rect.scale + rect.y0)
}

/// Sample heights and every monthly climate field from the nearest parent
/// pack cell for each new grid cell (JS height/temp/prec resample block).
fn sample_terrain(
    new_grid: &mut Grid,
    parent_grid: &Grid,
    parent_pack: &Pack,
    index: &CellIndex,
    rect: &SubmapRect,
) -> Vec<Option<u32>> {
    let n = new_grid.cells.len();
    let mut reverse_grid_map = vec![None; n]; // new grid cell -> old pack cell
    let months = parent_grid.climate.temperature.month_count();

    for (cell, point) in new_grid.points.iter().enumerate() {
        let (px, py) = inverse(rect, point.x, point.y);
        let Some(old_pack_cell) = index.nearest(px, py) else {
            continue;
        };
        let old_grid_cell = parent_pack.cells.grid_cell_indices[old_pack_cell as usize] as usize;
        reverse_grid_map[cell] = Some(old_pack_cell);

        new_grid.cells.heights[cell] = parent_grid.cells.heights[old_grid_cell];

        for field_pair in [
            (
                &mut new_grid.climate.temperature,
                &parent_grid.climate.temperature,
            ),
            (
                &mut new_grid.climate.sea_level_temperature,
                &parent_grid.climate.sea_level_temperature,
            ),
            (
                &mut new_grid.climate.precipitation_mm,
                &parent_grid.climate.precipitation_mm,
            ),
            (
                &mut new_grid.climate.solar_radiation,
                &parent_grid.climate.solar_radiation,
            ),
        ] {
            let (target, source) = field_pair;
            for month in 0..months {
                target.set(cell, month, source.get(old_grid_cell, month));
            }
        }
        if let Some(dist) = parent_grid
            .climate
            .distance_to_ocean_cells
            .get(old_grid_cell)
        {
            new_grid.climate.distance_to_ocean_cells[cell] = *dist;
        }
    }
    reverse_grid_map
}

/// Land-preserving smoothing (JS smoothHeightMap): never flips land/water.
fn smooth_heights(grid: &mut Grid) {
    let old: Vec<u8> = grid.cells.heights.clone();
    let n = grid.cells.len();
    for cell in 0..n {
        let neighbors: Vec<u16> = grid.cells.neighboring_cells[cell]
            .iter()
            .filter_map(|&nb| old.get(nb as usize).copied().map(u16::from))
            .collect();
        if neighbors.is_empty() {
            continue;
        }
        let mean = neighbors.iter().copied().sum::<u16>() as f64 / neighbors.len() as f64;
        let h = f64::from(old[cell]);
        grid.cells.heights[cell] = if h >= f64::from(SEA_LEVEL) {
            (mean.max(f64::from(SEA_LEVEL))) as u8
        } else {
            (mean.min(f64::from(SEA_LEVEL - 1))) as u8
        };
    }
}

/// Options the downstream regeneration stages read.
#[derive(Debug, Clone, Copy)]
pub struct SubmapOptions {
    pub lake_elevation_limit: u8,
    pub height_exponent: f64,
}

/// Build a fully regenerated + ported submap from a parent map.
///
/// Terrain/hydrology/biomes regenerate on sampled terrain; cultures, states,
/// religions, burgs, provinces, military and markers are ported by identity;
/// routes and zones regenerate. Returns `(grid, pack)`; the caller should
/// reuse the parent's RNG/seed so any fresh draws stay reproducible.
#[allow(clippy::too_many_arguments)]
pub fn build_submap(
    parent_grid: &Grid,
    parent_pack: &Pack,
    rect: &SubmapRect,
    seed: [u8; 32],
    edge_policy: crate::edge_policy::EdgePolicy,
    options: SubmapOptions,
    generation: &crate::options::GenerationOptions,
    rng: &mut StdRng,
) -> (Grid, Pack) {
    use crate::modules::{cultural, lakes, markup_pack, regraph, river_generator};

    let width = parent_grid.graph_width;
    let height = parent_grid.graph_height;

    // -- New coarse grid over the crop --
    let mut grid =
        Grid::with_edge_policy(rect.desired_cells, rng, seed, width, height, edge_policy);
    // Pre-size per-cell columns the sampler writes into (JS allocates
    // typed arrays up front).
    let n = grid.cells.len();
    let months = parent_grid.climate.temperature.month_count();
    grid.cells.heights = vec![0; n];
    grid.climate.temperature = crate::climate::ClimateField::filled(n, months, 0.0);
    grid.climate.sea_level_temperature = crate::climate::ClimateField::filled(n, months, 0.0);
    grid.climate.precipitation_mm = crate::climate::ClimateField::filled(n, months, 0.0);
    grid.climate.solar_radiation = crate::climate::ClimateField::filled(n, months, 0.0);
    grid.climate.distance_to_ocean_cells = vec![0.0; n];

    // -- Terrain sampling + optional smoothing --
    let index = CellIndex::build(&parent_pack.cells.center_points);
    let _reverse_grid_map = sample_terrain(&mut grid, parent_grid, parent_pack, &index, rect);
    if rect.smooth_heightmap {
        smooth_heights(&mut grid);
    }

    // -- Regenerated terrain layers (JS features/lakes/coastline stages) --
    features::markup_grid(&mut grid);
    let mut pack = regraph::regraph(&grid);
    markup_pack::markup_pack(&mut pack, edge_policy.wrap_x, width, height);
    lakes::assign_lake_heights(&mut pack);
    let working_heights: Vec<f32> = pack.cells.heights.iter().map(|&h| f32::from(h)).collect();
    lakes::detect_close_lakes(&mut pack, &working_heights, options.lake_elevation_limit);
    let _lake_out_cells =
        lakes::define_climate_data(&mut pack, &grid, &working_heights, options.height_exponent);
    river_generator::generate_rivers(&mut pack, &grid, generation, true);
    crate::modules::biomes::assign_biomes(&mut pack, &grid);
    cultural::rank_cells(&mut pack);

    // -- Porting: nearest old pack cell per new pack cell --
    let local_index = CellIndex::build(&pack.cells.center_points);
    let mut old_for_new = vec![0_u32; pack.cells.len()];
    for (new_cell, point) in pack.cells.center_points.iter().enumerate() {
        let (px, py) = inverse(rect, point.x, point.y);
        old_for_new[new_cell] = index.nearest(px, py).unwrap_or(0);
    }

    port_cultural_columns(parent_pack, &mut pack, &old_for_new);

    // Crop bounds in parent coordinates.
    let bounds = CropBounds {
        min_x: rect.x0,
        min_y: rect.y0,
        max_x: rect.x0 + f64::from(width) / rect.scale,
        max_y: rect.y0 + f64::from(height) / rect.scale,
    };

    let surviving = port_burgs(parent_pack, &mut pack, rect, &bounds, &local_index);
    let state_map = port_states(parent_pack, &mut pack, &surviving);
    port_provinces(parent_pack, &mut pack, &state_map);
    port_military_and_markers(parent_pack, &mut pack, &local_index, &state_map);

    // -- Regenerated overlays --
    crate::modules::routes_generator::generate_routes(&mut pack, &grid);
    crate::modules::zones_generator::generate_zones(&mut pack, rng);

    (grid, pack)
}

/// Copy culture/state/province/religion id columns through the mapping.
fn port_cultural_columns(parent: &Pack, pack: &mut Pack, old_for_new: &[u32]) {
    let n = pack.cells.len();
    let mut culture = vec![0_u32; n];
    let mut states_col = vec![0_i16; n];
    let mut provinces_col = vec![0_u32; n];
    let mut religions = vec![0_u32; n];
    for (new_cell, &old_cell) in old_for_new.iter().enumerate() {
        culture[new_cell] = parent.cells.culture_ids[old_cell as usize];
        states_col[new_cell] = parent.cells.state_ids[old_cell as usize];
        provinces_col[new_cell] = parent.cells.province_ids[old_cell as usize];
        religions[new_cell] = parent.cells.religion_ids[old_cell as usize];
    }
    pack.cells.culture_ids = culture;
    pack.cells.state_ids = states_col;
    pack.cells.province_ids = provinces_col;
    pack.cells.religion_ids = religions;
}

/// Parent-space crop bounds for inside tests.
struct CropBounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl CropBounds {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
}

fn contains_state(ids: &[i16], needle: i16) -> bool {
    ids.contains(&needle)
}
type SurvivalMap = std::collections::BTreeMap<u32, u32>;

/// Clone burgs whose parent cell lies in the crop; remap cells to the
/// nearest new pack cell and scale population (JS `copyBurgs`).
fn port_burgs(
    parent: &Pack,
    pack: &mut Pack,
    rect: &SubmapRect,
    bounds: &CropBounds,
    local_index: &CellIndex,
) -> SurvivalMap {
    let mut surviving = SurvivalMap::new();
    let mut burgs = vec![crate::entities::Burg::default()];
    let mut next_id = 1_u32;

    for old_burg in parent.burgs.iter().skip(1) {
        let Some(point) = parent.cells.center_points.get(old_burg.cell as usize) else {
            continue;
        };
        if !bounds.contains(point.x, point.y) {
            continue;
        }
        let (lx, ly) = project(rect, point.x, point.y);
        let Some(new_cell) = local_index.nearest(lx, ly) else {
            continue;
        };

        let mut b = old_burg.clone();
        b.index = next_id;
        b.cell = new_cell;
        b.population *= rect.population_scale;
        surviving.insert(old_burg.index, next_id);
        pack.cells.burg_ids[new_cell as usize] = next_id;
        burgs.push(b);
        next_id += 1;
    }

    pack.burgs = burgs;
    for burg in pack.burgs.iter_mut().skip(1) {
        burg.state_id = i32::from(pack.cells.state_ids[burg.cell as usize]);
    }
    surviving
}

/// Map a local submap point forward to parent coordinates (JS `projection`).
#[must_use]
pub fn project(rect: &SubmapRect, x: f64, y: f64) -> (f64, f64) {
    ((x - rect.x0) * rect.scale, (y - rect.y0) * rect.scale)
}

/// Clone surviving states; remap capitals and diplomacy references.
fn port_states(parent: &Pack, pack: &mut Pack, surviving_burgs: &SurvivalMap) -> SurvivalMap {
    let mut state_map = SurvivalMap::new();
    let neutral = parent.states.first().cloned().unwrap_or_default();
    let mut states = vec![neutral];

    for old_state in parent.states.iter().skip(1) {
        let id_i16 = i16::try_from(old_state.index).unwrap_or(i16::MAX);
        let capital_survives = surviving_burgs.get(&old_state.capital_burg).copied();
        let has_cells = contains_state(&pack.cells.state_ids, id_i16);
        if capital_survives.is_none() && !has_cells {
            continue;
        }

        let new_id = states.len() as u32;
        let mut s = old_state.clone();
        s.index = new_id;
        if let Some(new_capital) = capital_survives
            && let Some(b) = pack.burgs.get(new_capital as usize)
        {
            s.capital_burg = new_capital;
            s.center_cell = b.cell;
            pack.cells.burg_ids[b.cell as usize] = new_capital;
        } else if let Some((cell, _)) = pack
            .cells
            .state_ids
            .iter()
            .enumerate()
            .find(|(_, s)| **s == id_i16)
        {
            s.center_cell = cell as u32;
        }

        // Keep only diplomacy rows toward states that survive the crop.
        s.diplomacy.retain(|(other, _)| {
            state_alive(parent, pack, *other, surviving_burgs, state_map.len())
        });
        state_map.insert(old_state.index, new_id);
        states.push(s);
    }

    // Remap diplomacy ids to the new numbering.
    for s in states.iter_mut().skip(1) {
        s.diplomacy = s
            .diplomacy
            .iter()
            .filter_map(|(other, r)| {
                let old_id = u32::try_from(*other).ok()?;
                state_map.get(&old_id).map(|&new| (new as i32, *r))
            })
            .collect();
    }
    pack.states = states;
    state_map
}

fn state_alive(
    parent: &Pack,
    pack: &Pack,
    old_other: i32,
    surviving_burgs: &SurvivalMap,
    _built: usize,
) -> bool {
    let idx = usize::try_from(old_other).unwrap_or(usize::MAX);
    match parent.states.get(idx) {
        Some(o) => {
            surviving_burgs.contains_key(&o.capital_burg)
                || pack
                    .cells
                    .state_ids
                    .iter()
                    .any(|&s| s == i16::try_from(o.index).unwrap_or(i16::MAX))
        }
        None => false,
    }
}

/// Clone provinces with at least one owned cell; remap pole/state refs.
fn port_provinces(parent: &Pack, pack: &mut Pack, state_map: &SurvivalMap) {
    let mut provinces = vec![crate::entities::Province::default()];
    for old_province in parent.provinces.iter().skip(1) {
        let Some((first_owned, _)) = pack
            .cells
            .province_ids
            .iter()
            .enumerate()
            .find(|(_, p)| **p == old_province.index)
        else {
            continue;
        };
        let mut p = old_province.clone();
        p.pole_cell = first_owned as u32;
        p.state_id = state_map
            .get(&old_province.state_id)
            .copied()
            .unwrap_or(pack.cells.state_ids[first_owned].max(0) as u32);
        provinces.push(p);
    }
    pack.provinces = provinces;
}

/// Port regiments and markers by projecting their anchor cells into the crop.
fn port_military_and_markers(
    parent: &Pack,
    pack: &mut Pack,
    local_index: &CellIndex,
    state_map: &SurvivalMap,
) {
    let mut military = vec![crate::entities::Regiment::default()];
    for old_regiment in parent.military.iter().skip(1) {
        let Some(point) = parent.cells.center_points.get(old_regiment.cell as usize) else {
            continue;
        };
        let Some(new_cell) = local_index.nearest(point.x, point.y) else {
            continue;
        };
        let mut r = old_regiment.clone();
        r.cell = new_cell;
        r.state_id = state_map
            .get(&(old_regiment.state_id.max(0) as u32))
            .map_or(old_regiment.state_id, |&s| s as i32);
        military.push(r);
    }
    pack.military = military;

    let mut markers = vec![crate::entities::Marker::default()];
    for old_marker in parent.markers.iter().skip(1) {
        let Some(point) = parent.cells.center_points.get(old_marker.cell as usize) else {
            continue;
        };
        // Markers survive when their anchor's nearest new cell is land/water-
        // agnostic; we keep them unconditionally but re-anchor.
        let Some(new_cell) = local_index.nearest(point.x, point.y) else {
            continue;
        };
        let mut marker = old_marker.clone();
        marker.index = markers.len() as u32;
        marker.cell = new_cell;
        markers.push(marker);
    }
    pack.markers = markers;
}
