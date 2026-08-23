//! Submap resample tests (Milestone D2).

use fmg_core::app::App;
use fmg_core::modules::submap::SubmapRect;

fn parent_app() -> App {
    let mut app = App::default();
    app.with_desired_cells(4_000);
    app.with_seed([5_u8; 32]);
    app.generate();
    app
}

#[test]
fn submap_produces_populated_pack() {
    let parent = parent_app();

    let mut child = parent.clone_app();
    let rect = SubmapRect {
        x0: 200.0,
        y0: 150.0,
        scale: 2.0,
        desired_cells: 3_000,
        smooth_heightmap: true,
        population_scale: 1.0,
    };
    child.generate_submap(rect);

    assert!(
        child.state.pack.cells.len() > 1_000,
        "submap pack too sparse"
    );
}

#[test]
fn submap_is_deterministic_for_same_parent_and_rect() {
    let build = || {
        let mut app = {
            let mut a = App::default();
            a.with_desired_cells(4_000);
            a.with_seed([5_u8; 32]);
            a.generate();
            a
        };
        let rect = SubmapRect {
            x0: 180.0,
            y0: 120.0,
            scale: 1.7,
            desired_cells: 2_500,
            smooth_heightmap: false,
            population_scale: 1.25,
        };
        app.generate_submap(rect);
        let h = app.state.pack.cells.heights.clone();
        let burgs: Vec<(u32, u64)> = app
            .state
            .pack
            .burgs
            .iter()
            .skip(1)
            .map(|b| (b.cell, b.population.to_bits()))
            .collect();
        (h, burgs)
    };
    let a = build();
    let b = build();
    assert_eq!(a, b, "same parent + rect must resample identically");
}
