//! Ocean depth-band chains (port of `modules/ocean-layers.js`, headless).
//!
//! Walks the grid's water-depth bands (`coast_distances < 0`) along shared
//! vertices, producing one clipped polyline per contiguous band run —
//! the data the renderer strokes as layered ocean fills. Pure function of
//! the grid; limits (which depths to outline) are caller-supplied.

use delaunator::Point;

use crate::graph::Grid;
use crate::modules::features;

/// Compute ocean layer chains for the requested depth limits.
///
/// # Arguments
///
/// * `grid` - Coarse grid with `coast_distances` populated by markup
/// * `limits` - Negative band values to outline (e.g. `[-1, -2, -3]`);
///   JS `randomizeOutline` picks these in the UI layer
///
/// # Returns
///
/// `(depth_limit, polyline)` pairs; polylines are clipped to the map
/// rectangle with duplicate crossings (JS `clipPoly(points, 1)`).
#[must_use]
pub fn compute_chains(grid: &Grid, limits: &[i8]) -> Vec<(i8, Vec<Point>)> {
    let points_n = grid.cells.len();
    let mut used = vec![false; points_n];
    let mut chains: Vec<(i8, Vec<Point>)> = Vec::new();

    for (cell, used_cell) in used.iter_mut().enumerate() {
        let t = grid.cells.coast_distances[cell];
        if t >= 0 || *used_cell || !limits.contains(&t) {
            continue;
        }

        let Some(start_vertex) = find_start(grid, cell, t) else {
            continue;
        };
        *used_cell = true;

        let predicate = |v: usize| -> bool {
            grid.vertices.member_cells.get(v).is_some_and(|members| {
                members
                    .iter()
                    .any(|&c| grid.cells.coast_distances[c as usize] == t)
            })
        };
        let chain = features::connect_vertices(&grid.vertices, start_vertex, &predicate);
        if chain.len() < 4 {
            continue;
        }

        // Relax filter: keep every n-th vertex (n grows with depth) plus
        // any vertex touching a boundary point (JS relaxed filter).
        let relax = (1 + (-t) * 2).max(1) as usize;
        let relaxed: Vec<usize> = chain
            .iter()
            .enumerate()
            .filter(|(i, v)| i % relax == 0 || touches_boundary(grid, **v))
            .map(|(_, v)| *v)
            .collect();
        if relaxed.len() < 4 {
            continue;
        }

        let points: Vec<Point> = relaxed
            .iter()
            .map(|&v| grid.vertices.coordinates[v].clone())
            .collect();
        chains.push((t, points));
    }

    for (_, points) in &mut chains {
        *points = fmg_geom::clip::clip_polygon_to_rect_secure(
            points,
            f64::from(grid.graph_width),
            f64::from(grid.graph_height),
            true,
        );
    }

    chains.retain(|(_, points)| !points.is_empty());
    chains
}

/// Find an eligible starting vertex for the band walk around `cell`
/// (JS `findStart`).
fn find_start(grid: &Grid, cell: usize, t: i8) -> Option<usize> {
    let corners = &grid.cells.corner_vertices[cell];

    // Border cell: first corner whose member cells include a boundary point.
    if grid.cells.border_flags[cell] {
        let found = corners
            .iter()
            .find(|v| touches_boundary(grid, **v as usize));
        return found.map(|v| *v as usize);
    }

    // Interior: the corner adjacent to the first shallower-or-land neighbor.
    let shallower = grid.cells.neighboring_cells[cell]
        .iter()
        .position(|&c| grid.cells.coast_distances[c as usize] < t);
    shallower.and_then(|idx| corners.get(idx).map(|v| *v as usize))
}

/// Whether a vertex has at least one member cell id beyond the interior
/// range (i.e., it sits on the graph boundary ring).
fn touches_boundary(grid: &Grid, vertex: usize) -> bool {
    grid.vertices
        .member_cells
        .get(vertex)
        .is_some_and(|members| members.iter().any(|&c| c as usize >= grid.cells.len()))
}
