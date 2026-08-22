# The Two-Graph Model

The generator maintains **two Voronoi graphs** in sequence.

## Grid (`graph::Grid`) — coarse, climate-carrier

- Built first from a jittered lattice sized by `desired_cell_count`
  (default ≈100k), triangulated with `delaunator`, dualized to Voronoi cells
- Carries: heights, feature discovery, coast-distance rings, the monthly
  `Climate` fields, temperature lookups used by later stages
  (`annual_mean_temperature_celsius(&grid.climate, g)`), wind lanes,
  insolation
- EdgePolicy applies here: optional x-wrap via ghost-point triangulation and
  dedicated pole cells

## Pack (`pack::Pack`) — dense, world-carrier

- Produced by `modules/regraph.rs`: land cells are re-triangulated at higher
  density (plus thinned water cells and coastal midpoints) producing a fresh
  Voronoi graph roughly 0.6× the grid count on typical seeds
- Every cultural/hydrological artifact lives here: rivers, biomes,
  suitability/population columns, cultures/states/burgs/provinces/religions,
  routes/markers/zones

## Bridge

- `PackCells::grid_cell_indices: Vec<u32>` maps every pack cell to its grid
  parent. Consumers needing grid-only data (e.g. sea temperature for ports
  and searoutes) resolve through it:

```rust
let g = pack.cells.grid_cell_indices[cell] as usize;
let temp = crate::climate::annual_mean_temperature_celsius(&grid.climate, g);
```

## Why two graphs

JS does exactly this (grid for climate/perf, pack for detail). Keeping both
faithful preserves algorithm constants tuned against those densities and lets
climate run once on fewer cells while culture gets finer geometry.
