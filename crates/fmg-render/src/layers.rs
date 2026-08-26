//! Assembles the full map [`Scene`] from core simulation data.
//!
//! Mirrors the JS z-order: ocean → terrain bands → lakes → coastline →
//! regions → borders → routes → rivers.

use delaunator::Point;

use crate::scene::Scene;

const OCEAN_BASE: [u8; 4] = [68, 112, 181, 255];
const LAKE_FILL: [u8; 4] = [138, 180, 218, 255];

/// 6-color palette matching JS `d3.schemeSet2` used by `assignColors`.
pub const STATE_PALETTE: [[u8; 3]; 6] = [
    [102, 194, 165],
    [252, 141, 98],
    [141, 160, 203],
    [231, 138, 195],
    [166, 216, 84],
    [255, 217, 47],
];

/// Build a render-ready scene from grid and pack data.
///
/// Layers in z-order: ocean → terrain → lakes → states → borders →
/// routes → rivers.
pub fn build_map_scene(grid: &fmg_core::graph::Grid, pack: &fmg_core::pack::Pack) -> Scene {
    let mut scene = Scene::default();
    let w = f64::from(grid.graph_width);
    let h = f64::from(grid.graph_height);

    // -- Ocean base --
    {
        let ocean = scene.layer("ocean");
        ocean.fill(
            &[
                Point { x: 0.0, y: 0.0 },
                Point { x: w, y: 0.0 },
                Point { x: w, y: h },
                Point { x: 0.0, y: h },
            ],
            OCEAN_BASE,
        );
    }

    // -- Terrain bands --
    crate::terrain::add_terrain_layers(&mut scene, grid);

    // -- Lakes --
    {
        let lakes = scene.layer("lakes");
        for feature in pack.features.iter() {
            if feature.kind != fmg_core::modules::features::FeatureKind::Lake {
                continue;
            }
            let cells: Vec<Point> = (0..grid.cells.len())
                .filter(|&c| grid.cells.feature_ids[c] == feature.index)
                .map(|c| grid.points[c].clone())
                .collect();
            if cells.len() >= 3 {
                lakes.fill(&cells, LAKE_FILL);
            }
        }
    }

    // -- State body fills (per-cell polygons colored by state) --
    {
        let states_body = scene.layer("statesBody");
        for cell in 0..pack.cells.len() {
            let state_id = pack.cells.state_ids[cell];
            if state_id <= 0 || state_id as usize >= pack.states.len() {
                continue;
            }
            let color_index =
                pack.states[state_id as usize].color_index as usize % STATE_PALETTE.len();
            let color = STATE_PALETTE[color_index];
            let corners: Vec<Point> = grid.cells.corner_vertices[cell]
                .iter()
                .map(|&v| grid.vertices.coordinates[v as usize].clone())
                .collect();
            if corners.len() >= 3 {
                states_body.fill(
                    &corners,
                    [
                        color[0], color[1], color[2],
                        140, // semi-transparent so terrain shows through
                    ],
                );
            }
        }
    }

    // -- State border strokes (edges between different states) --
    {
        let borders = scene.layer("stateBorders");
        for cell in 0..pack.cells.len() {
            let own_state = pack.cells.state_ids[cell];
            if own_state <= 0 {
                continue;
            }
            let corners = &grid.cells.corner_vertices[cell];
            for (vi, &corner_v) in corners.iter().enumerate() {
                let next_corner_v = corners[(vi + 1) % corners.len()];
                // Find the neighbor across this edge.
                let neighbor = find_edge_neighbor(pack, cell, corner_v, next_corner_v);
                let Some(neighbor) = neighbor else { continue };
                let neighbor_state = pack.cells.state_ids[neighbor];
                if neighbor_state != own_state && neighbor_state > 0 {
                    // Border edge: stroke between the two corner vertices.
                    let p1 = &grid.vertices.coordinates[corner_v as usize];
                    let p2 = &grid.vertices.coordinates[next_corner_v as usize];
                    borders.stroke(&[p1.clone(), p2.clone()], 1.2, [80, 40, 40, 200]);
                }
            }
        }
    }

    // -- Rivers --
    {
        let rivers = scene.layer("rivers");
        for river in &pack.rivers {
            if river.points.is_empty() {
                continue;
            }
            let width = (river.width_km).clamp(0.3, 4.0);
            let points: Vec<Point> = river
                .points
                .iter()
                .map(|(x, y, _)| Point { x: *x, y: *y })
                .collect();
            rivers.stroke(
                &points,
                f32::from(width as u8).max(0.5),
                [70, 130, 180, 220],
            );
        }
    }

    // -- Routes (roads/trails/searoutes) --
    {
        let routes = scene.layer("routes");
        for route in &pack.routes {
            if route.cell_path.len() < 2 {
                continue;
            }
            let (color, width) = match route.kind {
                fmg_core::entities::RouteKind::Road => ([120, 60, 30, 200], 1.5),
                fmg_core::entities::RouteKind::Trail => ([140, 110, 80, 160], 0.8),
                fmg_core::entities::RouteKind::Searoute => ([60, 60, 140, 150], 0.8),
            };
            let path: Vec<Point> = route
                .cell_path
                .iter()
                .filter_map(|&cell| pack.cells.center_points.get(cell as usize).cloned())
                .collect();
            if path.len() >= 2 {
                routes.stroke(&path, width, color);
            }
        }
    }

    // -- State labels (position only; glyphs rendered by Phase 4) --
    {
        let labels = scene.layer("labels");
        for state in pack.states.iter().skip(1) {
            if state.center_cell as usize >= pack.cells.len() {
                continue;
            }
            let point = &pack.cells.center_points[state.center_cell as usize];
            labels.text(point.x, point.y, &state.full_name, 14.0, [40, 30, 20, 200]);
        }
    }

    // -- Burgs (dots at burg cells) --
    {
        let burg_icons = scene.layer("burgIcons");
        for burg in pack.burgs.iter().skip(1) {
            let Some(point) = pack.cells.center_points.get(burg.cell as usize) else {
                continue;
            };
            let r = if burg.is_capital { 3.0 } else { 1.8 };
            let color: [u8; 4] = if burg.is_capital {
                [120, 20, 20, 255]
            } else {
                [60, 40, 30, 220]
            };
            // Approximate dot as small filled quad.
            burg_icons.fill(
                &[
                    Point {
                        x: point.x - r,
                        y: point.y - r,
                    },
                    Point {
                        x: point.x + r,
                        y: point.y - r,
                    },
                    Point {
                        x: point.x + r,
                        y: point.y + r,
                    },
                    Point {
                        x: point.x - r,
                        y: point.y + r,
                    },
                ],
                color,
            );
        }
    }

    scene
}

/// Find the pack cell that shares the edge defined by two corner vertices.
fn find_edge_neighbor(
    pack: &fmg_core::pack::Pack,
    cell: usize,
    v_a: u32,
    v_b: u32,
) -> Option<usize> {
    let corners = &pack.cells.corner_vertices[cell];
    for &neighbor_id in &pack.cells.neighboring_cells[cell] {
        let n = neighbor_id as usize;
        if n >= pack.cells.corner_vertices.len() {
            continue;
        }
        let ncorners = &pack.cells.corner_vertices[n];
        let has_a = ncorners.contains(&v_a);
        let has_b = ncorners.contains(&v_b);
        if has_a && has_b {
            return Some(n);
        }
    }
    let _ = (v_a, v_b, corners);
    None
}
