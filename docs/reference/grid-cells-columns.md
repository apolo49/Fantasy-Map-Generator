# GridCells Columns Reference

`crates/fmg-core/src/cell.rs` — the coarse climate-carrier graph.

| Column | Type | Meaning |
|---|---|---|
| cell_indices | u32 | identity |
| neighboring_cells | Vec<Vec<u32>> | adjacency |
| corner_vertices | Vec<Vec<u32>> | polygon corners |
| border_flags | bool | map-edge cells (poles get true too) |
| heights | u8 | template output, sea = 20 |
| coast_distances | i8 | signed coast rings (land up from 1, water down to −10) |
| feature_ids | u32 | grid-stage features |

## Vertices (same file)

| Column | Type |
|---|---|
| coordinates | Vec<Point> |
| member_cells | Vec<Vec<u32>> |
| neighboring_vertices | Vec<Vec<u32>> |

## Grid extras (`graph.rs`)

`graph_width/graph_height`, `climate: Climate` (monthly fields),
`edge_policy: EdgePolicy`, `north_pole_index/south_pole_index: Option<usize>`.

Climate accessors used by pack stages:

```rust
climate::annual_mean_temperature_celsius(&grid.climate, g)
climate::annual_precipitation_mm(&grid.climate, g)
```
