# JS → Rust Mapping

Field, function, and concept translation table. `cells.*` refers to the
appropriate graph (grid or pack) as noted in the reference column docs.

## Per-cell columns

| JS | Rust | Notes |
|---|---|---|
| `cells.i` | `cell_indices` | identity index list |
| `cells.c` | `neighboring_cells` | `Vec<Vec<u32>>` |
| `cells.p` | `center_points` / grid `coordinates` | Point struct not tuple |
| `cells.h` | `heights` | u8 0–100 both graphs |
| `cells.t` | `coast_distances` | i8 signed rings; see constants.md |
| `cells.f` | `feature_ids` | feature id, 0 = none |
| `cells.area` | `polygon_areas` | u16 |
| `cells.harbor` | `water_neighbor_counts` | count of water neighbors |
| `cells.haven` | `haven_cells` | opposite-shore cell id |
| `cells.fl` | `river_fluxes` | **f32** (JS Uint16 wraps at 65535) |
| `cells.conf` | `confluence_fluxes` | f32 |
| `cells.r` | `river_ids` | river id, 0 = none |
| `cells.pop` | `rural_population` | f32 |
| `cells.s` | `suitability_scores` | f32 |
| `cells.culture` | `culture_ids` | u32, 0 = none |
| `cells.state` | `state_ids` | **i16**, 0 = neutral (JS 0 too) |
| `cells.province` | `province_ids` | u32, 0 = none |
| `cells.religion` | `religion_ids` | u32, 0 = none |
| `cells.burg` | `burg_ids` | u32, 0 = none |
| `cells.road` / route links | `road_flags` | bool; link maps deferred to renderer |
| `cells.g` | `grid_cell_indices` | pack→grid correspondence |
| `grid.cells.temp` | `climate::annual_mean_temperature_celsius(&grid.climate, g)` | monthly climate model |

## Entities

| JS object | Rust struct | Key renames |
|---|---|---|
| `pack.burgs[i]` | `Burg` | `b.capital` → `is_capital`, `b.port` stays feature-id-or-0, `b.type` → `burg_type` |
| `pack.states[s]` | `State` | `s.type` → `state_type: CultureType`, adds `form_name/full_name/area/neighbors/rural/urban/burgs_count` |
| `pack.cultures[c]` | `Culture` | `c.type` → `culture_type: CultureType` |
| `pack.religions[r]` | `Religion` | `expansion` string → `ReligionExpansion` enum; adds `origins` |
| `pack.provinces[p]` | `Province` | — |
| `routes[]` | `Route` + `RouteKind` | `{group}` → enum; `points` → `cell_path` |
| regiments | `Regiment` | adds `cell` |
| markers | `Marker` | icon = stable key, no emoji |
| zones | `Zone` | adds `name`; no color |

## Functions (representative)

| JS | Rust |
|---|---|
| `Math.random()` / `aleaPRNG(seed)` | threaded `&mut StdRng` |
| `P(x)` | `probability_utils::chance(x, rng)` |
| `gauss(m,d,min,max,dp)` | `probability_utils::gauss_clamped(...)` |
| `rw(obj)` | `probability_utils::weighted_choice(rng, &[(T,u32)])` |
| `rn(v,d)` | `number_utils::round_to(v, d)` |
| `minmax(v,a,b)` | `v.clamp(a,b)` |
| `d3.quadtree.find(…,r)` spacing | brute-force distance checks (< ~100 items) or BTreeMap probes |
| `dist2(a,b)` | inline squared-distance on Points |
| `FlatQueue` priority queue | `BinaryHeap` with reversed `Ord` (`total_cmp`) |
| `Names.getCulture(c)` | `NameGenerator::get_base_short(base, rng)` family |
| `getBasin(r)` recursion | memoized parent-chain walk (`naming.rs`) |
