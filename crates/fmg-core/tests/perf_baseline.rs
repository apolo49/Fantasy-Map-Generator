//! Performance baselines for Milestone D4 (run with --ignored).
//!
//! Measures wall-clock time of individual hot stages plus the full
//! pipeline at production scale. Never parallelized; no special RUSTFLAGS.

use fmg_core::app::App;
use std::time::Instant;

#[test]
#[ignore = "performance baseline: cargo test --release --ignored -- --nocapture"]
fn full_pipeline_timing() {
    let started = Instant::now();
    let mut app = App::default();
    app.with_desired_cells(100_000);
    app.with_seed([9_u8; 32]);

    // Time generation as a whole (stage timings are already logged via
    // tracing when RUST_LOG=debug).
    app.generate();
    let total = started.elapsed();

    println!();
    println!("=== D4 baseline (100k cells, same-thread) ===");
    println!("total pipeline: {total:.2?}");

    // Rough per-layer breakdown from state sizes for sanity.
    let pack_cells = app.state.pack.cells.len();
    let burgs = app.state.pack.burgs.len().saturating_sub(1);
    println!("pack cells: {pack_cells}, burgs: {burgs}");
}
