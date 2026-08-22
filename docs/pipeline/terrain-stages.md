# Terrain Stages (1–3)

## Grid generation — `graph.rs`

- Jittered lattice: `spacing = sqrt(graph_w*graph_h / desired_cells)`; points
  jittered within a cell fraction to break regularity
- Delaunator triangulates the point set; the dual gives Voronoi cells with
  explicit `neighboring_cells` and `corner_vertices`
- EdgePolicy (ADR from Milestone W):
  - `wrap_x`: seam-region points are duplicated ±graph_width as ghost points
    before triangulation so delaunator sees periodicity
  - dedicated pole cells (`north_pole_index`/`south_pole_index`) are ordinary
    cells — heights come from templates, only `border_flags` is special

## Heightmap — `heightmap.rs`

Fourteen templates transcribed **verbatim** from
`config/heightmap-template.js`; each template is a list of typed line/point
strokes (`Hill`, `Pit`, `Range`, `Trough`, `Strait`, `Mask`) resolved against
the graph.

Core formulas (bugs fixed here in Milestone A — see decisions.md):

```text
modify: h' = (h - 20) * m + 20        // NOT h - 20*m + 20
mask gradient is smooth, not integer-truncated
accumulation reads the height value, never an index cast
```

Land coverage target ≈50%; verified per template.

## Feature markup — `features::markup_grid`

- BFS flood fill classifies connected same-water-level regions into features
  (oceans, lakes, islands) on both graphs
- Coast-distance field: land rings count up from coast (`LAND_COAST=1`,
  `LANDLOCKED=2`, `DEEPER_LAND=3`…), water rings count down
  (`WATER_COAST=-1` … `DEEP_WATER_LIMIT=-10`)
- `connect_vertices` walks vertex rings around feature boundaries producing
  ordered outlines for later clipping/rendering prep

Outputs consumed downstream: `feature_ids`, `coast_distances`,
`FeatureCollection` (kind/is_land/touches_map_edge/cell_count/first_cell).
