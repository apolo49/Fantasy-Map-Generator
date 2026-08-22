# Fantasy Map Generator — Rust Port Handoff Document

> **Purpose**: Context restoration for the next session. Read this before touching any code.
>
> **Last updated**: End of Milestone B + W (EdgePolicy) + Milestone C0–C1 complete.
>
> **Branch**: `feature/rust` | **Latest commit**: `51c59365` (C1) | **Tests**: 135 green

---

## Project Overview

Complete rewrite of Azgaar's Fantasy Map Generator in Rust. The goal is a
headless simulation core (`fmg-core`) that produces identical-quality map data,
plus a native renderer/UI (`fmg-app`) using wgpu+egui, eventually targeting
both desktop (Vulkan) and web (WebGPU/WASM).

**Workspace layout:**
```
Cargo.toml              → workspace root
crates/
  fmg-core/             → simulation library (NO rendering)
    src/
      lib.rs            → module declarations + decoupling doc
      app.rs            → orchestration (generate pipeline)
      cell.rs           → GridCells/Vertices SoA storage
      edge_policy.rs    → WrapMode/pole configuration + distance helpers
      entities.rs       → Culture/Burg/State/etc entity structs
      graph.rs          → jittered lattice generation + Voronoi
      heightmap.rs      → 14 templates + Hill/Pit/Range/Trough/Strait/Mask ops
      options.rs        → Options (climate) + GenerationOptions (pipeline knobs)
      pack.rs           → PackCells SoA + River entity + cultural collections
      pipeline.rs       → lakes/framing glue between climate and regraph
      climate/
        mod.rs          → ClimateField/Climate structs, simulate(), BFS dist-to-ocean
        calendar.rs     → WorldCalendar (configurable orbital params for alien worlds)
        solar.rs        → Cooper declination + Duffie-Beckman insolation
        circulation.rs  → three-cell belts (ITCZ/trades/westerlies/polar easterlies)
        humidity.rs     → orographic precipitation engine (Magnus-Tetens saturation)
        classification.rs → Holdridge zones + Köppen codes + ecotone margins
      modules/
        biomes.rs       → Holdridge-driven biome assignment (13 FMG biomes)
        features.rs     → grid+pack feature discovery, connect_vertices, clip_poly
        markup_pack.rs  → pack-stage feature markup + harbor/haven + groups
        names/          → Markov name generator + 43 embedded bases
        regraph.rs      → densified pack graph from coarse grid
        river_generator.rs → full hydrology pipeline
        voronoi.rs      → Delaunay-based Voronoi construction
      utils/
        array_utils.rs  → unique_preserving_order
        common_utils.rs → squared_distance, nearest_segment_index
        number_utils.rs → round_to, normalized, interpolate
        probability_utils.rs → chance, gauss_clamped, parse_range_spec etc.
        string_utils.rs → capitalize_first, split_into_two_balanced
        unit_utils.rs   → TemperatureScale enum, format_si_count, parse_metric_count
  fmg-app/              → binary entry point (thin main.rs)
tools/
  generate_name_bases.ps1  → extracts name bases verbatim from JS source
modules/, utils/, main.js  → original JavaScript source (reference only)
```

---

## Completed Work

### Milestone A — Workspace Port (commit `f1956b51`)
- Restructured single crate into `fmg-core` lib + `fmg-app` bin workspace
- Grid generation (jittered lattice, Voronoi via delaunator crate)
- Heightmap: all 14 templates transcribed from `config/heightmap-template.js`
- Fixed 4 root causes of wrong land coverage:
  1. `modify()` land-multiply formula was `h - 20*m + 20` instead of `(h-20)*m + 20`
  2. `mask()` used integer division → binary mask instead of smooth gradient
  3. Accumulation loop cast a cell *index* to u8 instead of reading the height value
  4. All templates were placeholders — real ones now transcribed verbatim
- Feature discovery (BFS) with coastline-distance field on both grid and pack
- Names module: 43 Markov chains + embedded corpora generated verbatim from JS
  by `tools/generate_name_bases.ps1`
- Pipeline glue: depression lakes, near-sea breaching, map framing,
  globe coordinates, temperature model, wind-lane precipitation

### Milestone A+ Climate CL0–CL6 (commits `198ed446..dafac8dd`)
Physics-based monthly climate replacing legacy single-value columns:

| Module | What it does |
|---|---|
| `calendar.rs` | Configurable orbital parameters (tilt, rotation, period, months) for alien worlds |
| `solar.rs` | Cooper declination + Duffie-Beckman insolation |
| `circulation.rs` | Three-cell model: ITCZ rain band (wide swing), thermal equator (tight anchor for wind belts), Hadley/Ferrel/Polar meridional flow |
| `humidity.rs` | Deterministic lane walks carrying vapour; Magnus-Tetens saturation; orographic cooling at 0.08°C/unit; ITCZ convective Gaussian core |
| `classification.rs` | Holdridge life zones (PET = 1.65×ΣT⁺), Köppen codes, ecotone margins |

**Key bug fixed during verification**: Holdridge PET originally used 58.93×BT
which misclassified Amazon as arid by ~3×. Correct formula is 1.65 × Σ(positive
monthly temps).

### Milestone B — Hydrology & Terrain (commits `18d6754d..47ae085f`)
| Step | Module | What it does |
|---|---|---|
| B0 | plumbing | `connect_vertices`, `clip_poly`, `polygon_area`, FeatureGroup enum, extended Feature struct, River entity |
| B1 | `regraph.rs` | Densified pack graph: land + thinned water + coastal midpoints → fresh Voronoi |
| B2 | `markup_pack.rs` | Pack feature discovery, coast-distance field (both directions), harbor/haven columns, outline walks, groups (ocean/sea/gulf/continent/island/isle/lake-island/freshwater/salt/dry/lava/frozen/sinkhole) |
| B3 | `lakes.rs` | Closure detection (flood-fill spill test), Penman-style evaporation, inflow from shore precip via g-links, outlet registration |
| B4 | `river_generator.rs` | alter_heights → resolve_depressions → drain_water (height-descending sweep) → define_rivers (meandered polylines, discharge-scaled width) → downcut_rivers erosion |
| B5 | `biomes.rs` | Holdridge-driven layered assignment: overrides → Holdridge → Köppen → FMG matrix floor |
| B6 | wiring | Full pipeline in App::generate |

### Milestone W — EdgePolicy Wrap System (commits `d489ca8c..0d747014`)
Configurable edge behavior per map/submap:

```rust
pub struct EdgePolicy {
    pub wrap_x: bool,       // x-axis wraps seamlessly
    pub north_pole: bool,   // dedicated north pole cell
    pub south_pole: bool,   // dedicated south pole cell
}
```

Ghost-point triangulation duplicates seam-region points ±width so delaunator
sees periodic boundaries. Pole cells are ordinary grid cells (NOT forced to
ocean) whose heights emerge from templates naturally.

---

## Architecture Decisions (DO NOT CHANGE WITHOUT UNDERSTANDING WHY)

1. **Core/rendering decoupling**: `fmg-core` depends only on `delaunator`,
   `rand`, `log`, `thiserror`. No colors, icons, fonts, SVG paths, or
   rendering concepts in core. Renderer keys visual tables off stable ids.

2. **Holdridge-driven biomes**: Assignment priority = hard overrides (water→Marine,
   T<−5→Glacier, wetland rule) → Holdridge zone table → Köppen fallback →
   FMG matrix floor. User explicitly chose this over FMG-matrix-primary.

3. **Pole cells are ordinary cells**: NOT forced to ocean. Heights come from
   heightmap templates. They could be polar continents, ice sheets, or seas.
   Only special property: `border_flags = true`.

4. **Mean-monthly precipitation adapter**: Climate fields store monthly values.
   Downstream consumers use `annual_mean()` (mean-monthly mm) which matches
   JS prec scale (~10–200 range). Documented as calibration choice.

5. **Deterministic sorts**: `(height, cell_index)` tie-breaking replaces JS
   unstable sort ties. Documented divergence.

6. **Flux columns are f32**: JS used Uint16Array which wraps at 65535. We use
   f32 to avoid silent overflow on large maps.

7. **COA (coat of arms) deferred to D1**: Stubbed out entirely until then.

8. **Diplomacy fully ported**: Bilateral relations matrix (Enemy/Rival/Suspicious/
   Neutral/Friendly/Ally/Suzerain/Tributary) — user confirmed full port.

9. **Line power uses logarithmic formula** (user preference over JS lookup table):
   `line_power = 0.0353 * ln(cells_desired) + 0.4905`

---

## Bugs Found During Verification (all fixed)

| Bug | Where | Root cause | Fix |
|---|---|---|---|
| 96% land coverage | heightmap modify/mask | Wrong multiply formula, integer-truncated mask gradient, enumerate-tuple index cast bug, placeholder templates | Rewrote all four; verified ~50% land |
| Negative evaporation | lakes.rs | Penman formula goes negative below ~−13°C | Clamped to ≥0 |
| Index panic at poles | river_generator.rs:75 | app.rs overwrote pack heights (60k) with grid heights (100k) | Removed stale assignment |
| Resolution-dependent continentality | climate/mod.rs | BFS steps normalized by fixed /30 divisor | Now normalizes steps × spacing / (map_width × 0.4) |
| Vertical wind inversion | river_generator.rs | `southward = direction > 0` was backwards vs documented convention | Fixed to match docs |
| Dead columns survived deletion | cell.rs | PowerShell replace failed on line-ending mismatch | Manually removed with Edit tool |

---

## Current State (as of last session end)

- **135 tests passing**, clippy `-D warnings` clean, fmt clean
- **End-to-end verified** at 100k cells: 63k pack cells, 21k rivers, 24s total in debug, 1.67s in release
- **Entity structs defined** in `entities.rs`: Culture, Burg, State, Province,
  Religion, Regiment, Marker, Zone, Route, DiplomacyRelation, CultureType,
  FeatureGroup
- **Pack extended** with collections: cultures, burgs, states, religions,
  provinces, military, markers, zones (all empty Vec<T>, ready to fill)
- **GenerationOptions extended** with culture_count=12, state_count=15,
  size_variety=4.0, provinces_ratio=20.0, burgs_auto=true,
  depression_resolution_steps=250
- **PackCells gains burg_ids column** (Vec<u32>, 0=no burg)
- **Grid gains** edge_policy, graph_width, graph_height,
  north_pole_index, south_pole_index fields
- **Pack gains** north_pole_index, south_pole_index fields

---

## Roadmap — What Remains

### ✅ COMPLETED
| Milestone | Commits |
|---|---|
| A: Workspace port | f1956b51 |
| A+: Climate CL0–CL6 | 198ed446→dafac8dd |
| B: Hydrology & Terrain B0–B6 | 18d6754d→47ae085f |
| W: EdgePolicy W1–W4 | d489ca8c→0d747014 |

### ○ IN PROGRESS — Milestone C: Cultural Layer

#### C-prereq (PARTIALLY DONE — entities/options/PackCells exist, need compile check)
Entity structs written but not yet compiled/tested as a group. Verify build passes.

#### C0 — rank_cells (~0.5 day)
Fill `suitability_scores` and `rural_population` on PackCells.
Formula: biome habitability + river flux bonus + coast/harbor bonus − elevation
penalty, divided by 5 for suitability; multiplied by area ratio for population.
Uses `calculate_moisture()` already in biomes.rs.

#### C1 — Cultures Generator (~1–1.5 days)
Select culture archetypes weighted by probability, place centers at top-suitability
cells with min-distance rejection (biased random toward high scores), define types
from biome+harbor rules, assign expansionism, then BFS expansion with type-specific
cross-cost penalties. Key functions: `selectCultures`, `placeCenter`,
`defineCultureType`, `defineCultureExpansionism`, `expandCultures`.

Tests: ≥1 culture placed, every populated land cell assigned, types distributed.

#### C2 — Burgs & States (~1.5–2 days, most complex)
Place capitals at top-scored suitable cells with quadtree-style spacing rejection;
create States around them with names from culture bases; place towns at remaining
suitable cells; expand states via BFS using culture affinity + expansionism score;
normalize sizes (remove enclaves); find geographic poles (furthest-from-border
cells); assign burg features (port/citadel/temple/market/plaza/walls); generate
full bilateral diplomacy matrix; collect statistics.

Sub-functions: placeCapitals, createStates, placeTowns, expandStates,
normalizeStates, getPoles, specifyBurgs, collectStatistics, generateDiplomacy.

Tests: capitals exist, states non-empty, towns > capitals, state areas roughly
proportional to expansionism, diplomacy matrix symmetric.

#### C3 — Routes Generator (~1 day)
Pathfind roads between capital pairs (A*/Dijkstra on adjacency graph),
trails between towns→nearest road node, searoutes between port pairs.
Movement cost from biome movement_cost table.

Tests: routes connect expected endpoints, cost respects biome difficulty.

#### C4 — Religions Generator (~0.5–1 day)
Select religion types (Organized/Heresy/Cult/Folk), place centers,
hierarchical expansion (organized > heresy > cult > folk).

Tests: non-empty religion set, each has center + type.

#### C5 — Provinces Generator (~0.5 day)
Group burgs into provinces within states, resolve overlaps,
find geographic poles (furthest-from-border cells) for label placement.

Tests: provinces ⊆ states, each has pole.

#### C6 — Military Generator (~0.5 day)
Calculate total force per state from population + area, distribute across
regiments by unit-type weights (Infantry/Cavalry/Archers/Elephants/etc.).

Tests: regiments exist for large states, force totals match.

#### C7 — Markers Generator (~0.5 day)
Place markers by biome/culture rule table. MarkerKind enum for rendering later.

Tests: markers on valid terrain.

#### C8 — Zones Generator (~0.5 day)
Create zone polygons for climate regions.

Tests: zones cover expected area.

#### C9 — Deferred Naming Pass (~0.5 day)
Re-run Rivers.specify(), Features.specify(), lake naming now that cultures
exist. Uses existing names module with culture-specific bases.

Tests: named rivers/lakes/features have non-empty names.

---

### ○ PENDING — Milestone D: Tail & Performance

| Step | Content | Effort |
|---|---|---|
| D1 | COA generator (heraldry description structs, pure data) | 1–2 days |
| D2 | Submap/resample with per-submap EdgePolicy | 1 day |
| D3 | Map-name generation + CLI statistics summary | 0.5 day |
| D4 | Performance pass: rayon parallelization of hot loops (per-lane seeded RNG streams for determinism), preallocation audit, profile resolve_depressions | 1–2 days |
| D5 | Full-pipeline determinism test: same seed → byte-identical output | 0.5 day |

---

### ○ PENDING — Phase 2: Geometry Crate (fmg-geom)

New dependency crate for drawing-preparation geometry that operates ON core
data but isn't simulation logic:
- Contour tracing (ocean-layer depth bands)
- Generalized Sutherland–Hodgman polygon clipping
- Douglas-Peucker line simplification
- Label placement (pole-of-inaccessibility)

---

### ○ PENDING — Phase 3: Rendering (fmg-render, WebGPU/Vulkan)

Terrain mesh, water bodies, borders, labels, icons, COA rendering, PNG export.
Keys visual tables off entity ids (biome_id→colour, state_id→palette, etc.).

### ○ PENDING — Phase 4: UI (egui over wgpu)

All editors, overview dialogs, tools, options dialog, hotkeys.

### ○ PENDING — Phase 5: Persistence

Save/load .map files (JSON-in-JSZip matching original FMG format).
Cloud sync (Dropbox). Auto-update checking.

---

## Calibration Notes

| Issue | Status |
|---|---|
| Precip scale: our mean-monthly matches JS prec scale | ✅ documented adapter |
| Global precip was 10-20mm/yr → fixed by adding convective base rainfall | ✅ now 350-1100mm/yr depending on latitude |
| Land coverage was 96% → fixed by template/formula corrections | ✅ now ~50% on continents |
| Holdridge PET was 58.93×BT → corrected to 1.65×ΣT⁺ | ✅ Amazon now correctly Humid |
| Global mean precip still runs somewhat dry vs Earth (~160mm equiv vs ~1000mm) | ⚠️ tune RAIN_SCALE_MM/drizzle constants with Milestone B/C feedback |
| resolve_depressions takes ~18s at 100k cells | ⚠️ profile in D4 perf pass |

---

## Key JS→Rust Mapping Notes

| JS Concept | Rust Equivalent |
|---|---|
| `grid.cells.t` | `grid.cells.coast_distances` |
| `grid.cells.f` | `grid.cells.feature_ids` |
| `grid.cells.prec` | `climate::annual_precipitation_mm(grid.climate, g)` |
| `grid.cells.temp` | `climate::annual_mean_temperature_celsius(grid.climate, g)` |
| `pack.cells.fl` | `pack.cells.river_fluxes` (f32 not u16) |
| `pack.cells.r` | `pack.cells.river_ids` |
| `pack.cells.conf` | `pack.cells.confluence_fluxes` (f32 not u16) |
| `pack.cells.haven` | `pack.cells.haven_cells` (cell ID not direction) |
| `pack.cells.harbor` | `pack.cells.water_neighbor_counts` |
| `Math.random()` | Threaded `&mut StdRng` |
| `aleaPRNG(seed)` | `StdRng::from_seed(seed_bytes)` |
| `d3.quadtree` spacing checks | Brute-force distance check (fewer than 100 items) |
| Unstable `sort((a,b)=>h[b]-h[a])` | Stable sort with `(height, cell_id)` tie-break |
| Anonymous feature objects | Typed `Feature` struct with Option fields |
| `feature.type = "ocean"` string | `FeatureKind::Ocean` enum |
| `feature.group = "freshwater"` string | `FeatureGroup::Freshwater` enum |
| Uint8Array prec (clamped 255) | f32 mm (no clamp needed) |
| `rn(v, d)` | `number_utils::round_to(v, d)` |
| `minmax(v, lo, hi)` | `v.clamp(lo, hi)` (std) |
| `P(probability)` | `probability_utils::chance(p, rng)` |
| `gauss(mean, dev, min, max, dp)` | `probability_utils::gauss_clamped(rng, ...)` |

---

## Testing Strategy

- Structural tests per module with fixed seeds
- Earth-pattern validation suite (equatorial wet belt, subtropical aridity,
  polar caps, determinism)
- Integration tests wired into App::generate
- No bit-exact JS parity (user chose structural approach)
- Performance assertions (<3s climate at 100k cells)

---

## Known Limitations (not bugs)

1. Global mean precipitation runs somewhat dry vs Earth — pattern-correct but
   needs constant tuning with river/lake feedback from Milestone C
2. `resolve_depressions` is slow (~18s at 100k) — optimize in D4
3. Truncated neighbor fans at hull corners — same as JS, tolerated downstream
4. Heightmap sinusoid sags ~1° at equinoxes vs almanac — documented Cooper
   approximation limitation
5. Ghost-cell outlines stop at seam rather than wrapping (cosmetic; can fix
   with ghost_to_real wrapping if needed)

---

## How to Continue

1. Run `cargo test` to verify baseline (should be ~120 tests green)
2. Check `git log --oneline` for context
3. Start executing C0 (rank_cells) following the plan above
4. After each step: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`
5. Commit after each step with descriptive message
6. When Milestone C is done, proceed to Milestone D

---

## File Corruption Warning

PowerShell here-string operations (`@'...'@` and `"..."`) corrupt Rust files
when they contain backticks or escaped quotes. ALWAYS use Write/Edit tools
for file modifications. If you must use PowerShell, use single-quoted
here-strings `@'...'@` and never embed backtick or escaped-quote sequences.

---

## Restoring Session

`opencode -s ses_fdb1cfdd0ffejcuayM5nnt4J69`
