# Hydrology Stages (5–8)

## Regraph — `regraph.rs` (stage 5)

Densifies the grid into the pack graph: land cells re-triangulated at higher
resolution + thinned deep-water cells + coastal midpoints → fresh Voronoi.
Initializes pack columns; per-cell id columns are sized later by `rank_cells`
(ADR-12).

## Pack markup — `markup_pack.rs` (stage 6)

- Feature discovery on the denser graph (same BFS approach as grid stage)
- Coast-distance field in **both** directions (land rings up, water rings down)
- Harbor data: `water_neighbor_counts` (# water neighbors) and
  `haven_cells` (opposite shore cell across a strait/bay) — ports and naval
  logic key off these
- Outline walks (`connect_vertices`) → `outline_vertices` per feature;
  named groups assigned here (ocean/sea/gulf/continent/island/isle/
  lake-island/freshwater/salt/dry/lava/frozen/sinkhole)

## Lakes — `lakes.rs` (stage 7)

- Closure detection: flood-fill spill test distinguishes closed basins from
  open bays
- `assign_lake_heights`: surface = min shoreline height −
  `LAKE_ELEVATION_DELTA` (0.1)
- Penman-style evaporation, clamped ≥0 (negative below ≈−13 °C was a fixed
  bug)
- Inflow accumulation from shore precipitation; outlet registration for
  through-flow lakes

## Rivers — `river_generator.rs` (stage 8)

Pipeline within the pipeline:

1. `alter_heights` — domain shaping near water
2. `resolve_depressions` — priority-flood filling of interior sinks
   (**~18 s @100k — D4 target**)
3. drain-water sweep descending by height accumulates `river_fluxes`
   (f32) and `confluence_fluxes`
4. `define_rivers` — threshold flux spawns rivers; main stems traced
   source→mouth with meandered polylines (`River.points`), discharge-scaled
   widths (`width_km = ((offset/1.5)^1.8)`)
5. `downcut_rivers` — erosion lowers valley cells along courses

Naming happens much later (stage 18, `naming.rs`) once cultures exist.
