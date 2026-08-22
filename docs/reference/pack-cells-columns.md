# PackCells Columns Reference

`crates/fmg-core/src/pack.rs`. All Vec lengths equal `pack.cells.len()`
after `rank_cells`; JS field names in brackets.

| Column | Type | Meaning [JS] |
|---|---|---|
| cell_indices | u32 | identity [cells.i] |
| center_points | Point | centroid coordinates [cells.p] |
| grid_cell_indices | u32 | pack→grid parent [cells.g] |
| neighboring_cells | Vec<Vec<u32>> | adjacency [cells.c] |
| corner_vertices | Vec<Vec<u32>> | cell polygon corners |
| heights | u8 | 0–100, sea = 20 [cells.h] |
| polygon_areas | u16 | cell area units [cells.area] |
| coast_distances | i8 | signed coast rings (see constants) [cells.t] |
| feature_ids | u32 | owning feature, 0=none [cells.f] |
| border_flags | bool | touches map boundary |
| haven_cells | u32 | opposite shore cell, 0=none [cells.haven] |
| water_neighbor_counts | u8 | # water neighbors [cells.harbor] |
| burg_ids | u32 | burg on cell, 0=none [cells.burg] |
| culture_ids | u32 | culture, 0=none [cells.culture] |
| state_ids | i16 | owner state, 0=neutral [cells.state] |
| province_ids | u32 | province, 0=none [cells.province] |
| religion_ids | u32 | religion, 0=none [cells.religion] |
| biome_ids | u8 | biome id [cells.biome] |
| rural_population | f32 | cells.pop |
| river_fluxes | f32 | discharge proxy [cells.fl] — f32 not Uint16 |
| river_ids | u32 | river through cell, 0=none [cells.r] |
| confluence_fluxes | f32 | junction accumulation [cells.conf] |
| suitability_scores | f32 | rank_cells score [cells.s] |
| road_flags | bool | route passes here [cells.road/links] |

Pack also carries: `rivers: Vec<River>` (+name/type), `routes`,
`features: FeatureCollection`, `cultures/burgs/states/religions/provinces/
military/markers/zones`, pole indices.
