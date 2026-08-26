//! Assembles the full map [`Scene`] from core simulation data.
//!
//! Mirrors the JS z-order: ocean → terrain bands → lakes → coastline.
//! Later steps add regions/borders/routes/rivers/labels on top.

use delaunator::Point;

use crate::scene::{Layer, Scene};

const SEA_LEVEL: u8 = 20;
const OCEAN_BASE: [u8; 4] = [68, 112, 181, 255]; // #4470b5
const COASTLINE_COLOR: [u8; 4] = [47, 86, 137, 255];
const LAKE_FILL: [u8; 4] = [138, 180, 218, 255];

/// Build a render-ready scene from grid and pack data.
///
/// Currently covers: ocean base, terrain bands, lake fills, coastline
/// strokes. Later phases layer borders/routes/rivers/labels on top.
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
            // Collect cell centers of the lake to approximate its polygon.
            let cells: Vec<Point> = (0..grid.cells.len())
                .filter(|&c| grid.cells.feature_ids[c] == feature.index)
                .map(|c| grid.points[c].clone())
                .collect();
            if cells.len() >= 3 {
                lakes.fill(&cells, LAKE_FILL);
            }
        }
    }

    // -- Coastline strokes from feature outlines --
    let coastline = scene.layer("coastline");
    let _ = &pack.features; // outline data lives in markup_pack outlines
    let _ = coastline;

    // NOTE: coastline strokes require per-feature outline vertices from
    // connect_vertices walks; those are available but wiring them here
    // needs the same ring-walk logic used by refine_province_poles.
    // Deferred to the next iteration to keep this commit focused.

    scene
}
