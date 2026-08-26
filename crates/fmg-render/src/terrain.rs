//! Terrain band rendering: converts grid heights to filled contour layers.
//!
//! Port of the core logic in `draw-heightmap.js`: cells are grouped into
//! height bands; boundary outlines per band are traced and filled with a
//! color interpolated from the natural palette.

use delaunator::Point;

use crate::scene::{Layer, Scene};

/// Anchor colors for the "natural" scheme (JS `heightmapColorSchemes.natural`).
const NATURAL_STOPS: &[([u8; 3], f64)] = &[
    ([255, 255, 255], 0.00), // white (deep ocean / lowest)
    ([238, 238, 204], 0.25), // #EEEECC (shoreline)
    ([210, 180, 140], 0.50), // tan (lowland)
    ([0, 128, 0], 0.75),     // green (highland)
    ([0, 128, 128], 1.00),   // teal (peak)
];

const SEA_LEVEL: u8 = 20;

/// Interpolate the natural palette at normalized position `t` (0..1).
#[must_use]
pub fn natural_color(t: f64) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let segments = NATURAL_STOPS.len() - 1;
    let seg_t = t * segments as f64;
    let seg = ((seg_t as usize).min(segments - 1)).max(0);
    let local_t = (seg_t - seg as f64).clamp(0.0, 1.0);

    let (color_a, _pos_a) = NATURAL_STOPS[seg];
    let (color_b, _pos_b) = NATURAL_STOPS[seg + 1];
    let mix = |av: u8, bv: u8| -> u8 {
        (f64::from(av) * (1.0 - local_t) + f64::from(bv) * local_t) as u8
    };
    [
        mix(color_a[0], color_b[0]),
        mix(color_a[1], color_b[1]),
        mix(color_a[2], color_b[2]),
        255,
    ]
}

/// Map grid height (0–100) to a natural-scheme RGBA color.
#[must_use]
pub fn height_color(height: u8) -> [u8; 4] {
    // JS: scheme(1 - (value < 20 ? value - 5 : value) / 100)
    let v = if height < SEA_LEVEL {
        f64::from(height.saturating_sub(5))
    } else {
        f64::from(height)
    };
    natural_color(1.0 - v / 100.0)
}

/// Generate terrain fill layers from grid heights.
///
/// Cells are grouped into bands of [`BAND_WIDTH`] units; boundary outlines
/// per band are traced and filled bottom-to-top.
pub fn add_terrain_layers(scene: &mut Scene, grid: &fmg_core::graph::Grid) {
    const MAX_HEIGHT: u8 = 100;
    let points_n = grid.cells.len();

    let mut sorted: Vec<(usize, u8)> = (0..points_n).map(|c| (c, grid.cells.heights[c])).collect();
    sorted.sort_by_key(|&(_, h)| h);

    let mut used = vec![false; points_n];

    // Iterate unique heights ascending.
    let mut height_idx = 0_usize;
    while height_idx < sorted.len() {
        let h = sorted[height_idx].1;
        if h == 0 {
            // Skip zero-height cells (deep ocean base).
            while height_idx < sorted.len() && sorted[height_idx].1 == 0 {
                height_idx += 1;
            }
            continue;
        }

        let mut layer = Layer::new("terrs");
        let color = height_color(h);

        // Walk all cells at exactly this height that haven't been consumed.
        while height_idx < sorted.len() && sorted[height_idx].1 == h {
            let cell = sorted[height_idx].0;
            height_idx += 1;
            if used[cell] {
                continue;
            }
            // Only trace cells on the boundary of this height level.
            let on_border = grid.cells.neighboring_cells[cell]
                .iter()
                .any(|&nb| grid.cells.heights[nb as usize] < h);
            if !on_border {
                continue;
            }

            let Some(start_vertex) = find_height_start(grid, cell, h) else {
                continue;
            };
            used[cell] = true;

            let predicate = |v: usize| -> bool {
                grid.vertices
                    .member_cells
                    .get(v)
                    .is_some_and(|members: &Vec<u32>| {
                        members.iter().any(|&c| grid.cells.heights[c as usize] >= h)
                    })
            };
            let chain = fmg_core::modules::features::connect_vertices(
                &grid.vertices,
                start_vertex,
                &predicate,
            );
            if chain.len() < 3 {
                continue;
            }

            let points: Vec<Point> = chain
                .iter()
                .map(|&v| grid.vertices.coordinates[v].clone())
                .collect();
            layer.fill(&points, color);
        }

        if !layer.ops.is_empty() {
            scene.layers.push(layer);
        }
    }
    let _ = MAX_HEIGHT;
}

/// Find a starting vertex adjacent to a cell below `h` (JS findStart analog).
fn find_height_start(grid: &fmg_core::graph::Grid, cell: usize, h: u8) -> Option<usize> {
    if grid.cells.border_flags[cell] {
        return grid.cells.corner_vertices[cell]
            .iter()
            .find(|&&v| {
                grid.vertices
                    .member_cells
                    .get(v as usize)
                    .is_some_and(|ms: &Vec<u32>| ms.iter().any(|&c| c as usize >= grid.cells.len()))
            })
            .map(|&v| v as usize);
    }

    let shallower = grid.cells.neighboring_cells[cell]
        .iter()
        .position(|&c| grid.cells.heights[c as usize] < h)?;
    grid.cells.corner_vertices[cell]
        .get(shallower)
        .map(|&v| v as usize)
}
