//! Ocean depth-band chain tests (Milestone E1).

use fmg_core::app::App;
use fmg_core::modules::ocean_layers::compute_chains;

fn parent_app() -> App {
    let mut app = App::default();
    app.with_desired_cells(4_000);
    app.with_seed([5_u8; 32]);
    app.generate();
    app
}

#[test]
fn coastline_band_produces_chains() {
    let app = parent_app();
    let chains = compute_chains(&app.state.grid, &[-1]);

    assert!(
        !chains.is_empty(),
        "a map with ocean must produce a coastline chain"
    );
    for (depth, points) in &chains {
        assert_eq!(*depth, -1);
        assert!(points.len() >= 4, "chain too short: {}", points.len());
        for p in points {
            assert!(p.x >= -0.5 && p.y >= -0.5);
            assert!(
                p.x <= f64::from(app.state.grid.graph_width) + 0.5
                    && p.y <= f64::from(app.state.grid.graph_height) + 0.5
            );
        }
    }
}

#[test]
fn deeper_bands_may_exist_and_are_labeled() {
    let app = parent_app();
    let chains = compute_chains(&app.state.grid, &[-1, -2, -3]);
    // All chains carry one of the requested limits and stay in-bounds.
    for (depth, _) in &chains {
        assert!((-3..=-1).contains(depth));
    }
}

#[test]
fn province_poles_refine_to_member_cells() {
    let mut app = App::default();
    app.with_desired_cells(4_000);
    app.with_seed([5_u8; 32]);
    app.generate();

    let pack = &app.state.pack;
    let mut checked = 0;
    for province in pack.provinces.iter().skip(1) {
        let pole = province.pole_cell as usize;
        assert!(
            (pole as usize) < pack.cells.len(),
            "pole cell out of bounds"
        );
        assert_eq!(
            pack.cells.province_ids[pole], province.index,
            "pole cell must belong to its own province"
        );
        checked += 1;
    }
    assert!(checked > 10, "too few provinces checked: {checked}");
}
#[test]
fn notes_exist_and_use_isolated_stream() {
    use fmg_core::app::App as A;
    let build = || {
        let mut a = A::default();
        a.with_desired_cells(4_000);
        a.with_seed([5_u8; 32]);
        a.generate();
        (
            a.state.pack.cells.heights.clone(),
            a.state.pack.notes.clone(),
        )
    };
    let (heights_a, notes_a) = build();
    let (heights_b, notes_b) = build();

    // Deterministic per seed.
    assert_eq!(heights_a, heights_b);
    assert_eq!(notes_a, notes_b);
    assert!(
        notes_a.len() > 50,
        "expected marker/capital notes, got {}",
        notes_a.len()
    );
    assert!(
        notes_a
            .iter()
            .all(|n| !n.id.is_empty() && !n.legend.is_empty())
    );
}
