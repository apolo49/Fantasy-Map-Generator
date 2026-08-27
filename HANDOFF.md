# Fantasy Map Generator — Rust Port Handoff Document

> **Purpose**: Context restoration for the next session. Read this before touching any code.
>
> **Deep documentation**: docs/ — architecture, per-stage pipeline guides, algorithm
> deep-dives, entity/column/option references, ADR log, deferred-work registry.
> Start at docs/README.md. This file stays the short session digest.
>
> **Last updated**: Phase 3 rendering complete + Phase 4 CPU rasterizer (fmg-ui display bug fixed).
>
> **Branch**: `feature/rust` | **Latest commit**: see git log | **Tests**: 196 green + 3 harness/submap/perf suites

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
        astar.rs        → A* search (port of pathfinding crate, in-house)
        array_utils.rs  → unique_preserving_order
        common_utils.rs → squared_distance, nearest_segment_index
        number_utils.rs → round_to, normalized, interpolate
        probability_utils.rs → chance, gauss_clamped, parse_range_spec etc.
        string_utils.rs → capitalize_first, split_into_two_balanced
        unit_utils.rs   → TemperatureScale enum, format_si_count, parse_metric_count
  fmg-geom/             → drawing-preparation geometry (clip, simplify, label, contour)
  fmg-render/           → wgpu offscreen renderer (Scene model, lyon tessellation)
  fmg-ui/               → egui-based interactive UI (Phase 4)
  fmg-app/              → binary entry point (thin main.rs)
tools/
  generate_name_bases.ps1  → extracts name bases verbatim from JS source
  generate_coa_tables.ps1  → extracts heraldry tables for COA generation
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

### Milestone C (partial) — Cultural Layer (commits `c9a7a218..6e0d7690`)
| Step | Module | What it does |
|---|---|---|
| C0 | `cultural.rs` | rank_cells: suitability + rural population from biome/flux/coast/elevation |
| C1 | `cultures_generator.rs` | archetype selection, center placement w/ min-distance rejection, type/expansionism assignment, BFS expansion |
| C2 | `burgs_and_states.rs` | capitals + towns (spacing rejection), state creation + priority-flood expansion (culture/population/biome costs), enclave normalization, diplomacy matrix |
| C3 | `provinces_generator.rs` | burg-anchored provinces, elevation-band flood, border justification, wild/colonial provinces ("New X"), stats rollup |
| wire | `app.rs` | full cultural chain in pipeline; end-to-end verified |

**Integration bugs found on first full runs (all fixed in `6e0d7690`):**
1. Per-cell id columns never sized post-regraph → `ensure_column_len` in rank_cells
2. Town/capital spacing used placeholder map span 700 → `map_span()` from bounding box
3. `expand_states` read empty `pack.states` local before assignment → takes states slice explicitly

**Known stubs awaiting later steps:**
- `define_state_forms`: theocracy branch awaits religions; form tiers flat until stats exist
- `define_burg_features` computes citadel/walls/plaza but entity lacks fields to store them
- Province `pole_cell` is the center burg cell; true pole-of-inaccessibility deferred to fmg-geom


### Milestone C (continued) — C4/C5/C6 (commits `f9450df2..e0594e09`)
| Step | Module | Notes |
|---|---|---|
| C4-prep | burgs_and_states refactor | forms/burg-features split to pipeline positions; Burg flags stored; collect_statistics moved AFTER pack.states assignment (empty-pack bug); full form tiers |
| C4 | routes_generator.rs | Urquhart via delaunator (usize::MAX hull sentinel != JS -1!), Dijkstra w/ JS costs, corridor reuse, segmentation; road_flags column |
| C5 | religions_generator.rs | folk per culture, spaced organized/cult/heresy cores, expansion modes, road-discounted flood, origins, center fixing |
| C6 | military_generator.rs | alert rates, default roster platoons, terrain buckets; quadtree merge deferred to D4 |

**End-to-end**: routes 11646, religions 18, regiments 17025 on default seed.

### Milestone C final steps (commits 361f270c..7653bdd2)
| Step | Module | Notes |
|---|---|---|
| C7 | markers_generator.rs | 32 rule tables, JS quantity curve, occupied-cell guard; icons = stable keys; notes/legends deferred |
| C8 | zones_generator.rs | 11 event kinds w/ JS quantities+blob sizes; diplomacy proxy for campaign anchors; Zone.name added |
| C9 | naming.rs | specify_rivers (basins, culture names, riverTypes nouns) + name_lakes |

**Final pipeline order in App::generate (verified == main.js):**
rank_cells -> cultures -> burgs/states -> routes -> religions ->
define_state_forms -> provinces -> define_burg_features ->
Rivers.specify/lake names -> military -> markers -> zones

**End-to-end (default seed)**: 12 cultures, 15 states, ~9000 burgs,
~2000 provinces, ~11600 routes, 18 religions, ~17000 regiments,
~900 markers, ~14 zones.

**Deferred to later milestones**: COA (D1), adjective titles +
full religion/meaning wordlists (names-data pass), notes/legends
(Phase 5), province true poles (fmg-geom), regiment quadtree merge (D4).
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

10. **fmg-core is logic/data only** (user directive): all rendering concepts —
    point-resampled route polylines, colors, icons, strokes, notes — live in
    graphical crates (`fmg-geom`, `fmg-render`). Core stores lean equivalents:
    routes as `{kind, feature_id, cell_path, burgs}`, zones as `{kind, cells}`.
    Behavior must stay entirely faithful to JS; representation may be leaner.

11. **JS pipeline order is authoritative**: `rankCells → Cultures →
    BurgsAndStates.generate → Routes → Religions → defineStateForms →
    Provinces → getPoles → defineBurgFeatures → Rivers.specify →
    Features.specify → Military → Markers → Zones`. Our C2 initially bundled
    state-forms/burg-features inside `generate_burgs_and_states`; these are
    being split out to standalone pipeline steps (C4-prep).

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
| copy_from_slice panic in cultures | cultural.rs | Per-cell id columns never sized after regraph | `ensure_column_len` sizes culture/burg/state/province/religion columns |
| 0 burgs generated | burgs_and_states.rs | Spacing formula used placeholder map span (700) → initial spacing <1 skipped loop | `map_span()` derives real dimensions from cell bounding box |
| States never expanded (all cells neutral) | burgs_and_states.rs | `expand_states` read `pack.states` before that field was populated; capitals/expansionism lookups failed silently | Takes local `states: &[State]` + `capital_cells` as explicit args |

---

## Current State (as of last session end)

- **196 tests passing**, clippy `-D warnings` clean, fmt clean
- **End-to-end cultural layer verified**: 12 cultures, 15 states, 3526 burgs,
  1053 provinces in ~0.4s release on default seed
- **Pack optimization**: 839ms -> 102ms (7.3x speedup via priority-flood)
- **Cultural optimization**: 1250ms -> 384ms (3.3x via buffer reuse + pre-filter)
- **A* pathfinding**: reference astar.rs ported to `utils/astar.rs`, wired into routes_generator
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

**Numbering note**: the original plan had Routes=C3 / Provinces=C5. Provinces
was completed early (as C3 above). Remaining steps are renumbered:

#### DONE: rank_cells (C0), cultures (C1), burgs/states (C2), provinces (C3), pipeline wiring

#### C4-prep — Faithfulness refactor (~0.5 day)
1. Split `define_state_forms` + `define_burg_features` out of
   `generate_burgs_and_states` into standalone pub fns invoked from
   `App::generate` at their JS pipeline positions (forms after religions;
   burg features after provinces)
2. Entity extensions: `Burg{port,citadel,walls,plaza,temple,shanty}` actually
   stored by specify_burgs/define_burg_features (currently computed then
   dropped); `Regiment.cell`; `Religion{expansion,expansionism}`; new `Route`
   entity; road-marking column on cells
3. `collect_statistics`: state area (sum of polygon areas), neighbors, center
   via multi-source BFS pole approximation -> enables full JS form-tier logic

NOTE: this refactor shifts the RNG stream; downstream outputs will differ
from the 6e0d7690 run. Structural tests must still pass.

#### C4 — Routes Generator (~1 day)
Main roads between capital pairs (Dijkstra on pack adjacency, biome movement
cost + elevation bands), trails from towns to nearest road node, searoutes
between port pairs across water (haven/harbor columns). Urquhart graph on cell
centers via delaunator (already a dep) prunes local connections exactly like
JS. Mark cells with road flags for downstream markers (bridges). New Route
entity: `{index, kind: Road|Trail|Searoute, feature_id, cell_path, burgs}`.

Tests: roads connect same-feature capitals; trails terminate on roads;
searoutes link ports; determinism under fixed seed.

#### C5 — Religions Generator (~1 day)
Port religions-generator.js: folk religions per culture, organized religions
(gauss count, candidate cells near culture centers), specify types/forms/
deities, `expansion` modes global/culture/state, defineOrigins heresies/cults
near organized centers, hierarchical priority expansion (organized > heresy >
cult > folk) with passage costs, spreadFolkReligions. Then wire theocracy:
state form "Theocracy" when dominant religion expansion == "state"; temple
rule in define_burg_features reads religion_ids + theocracy states.

Tests: every culture has a religion; populated land covered; theocracy states
appear on suitable seeds; determinism.

#### C6 — Military Generator (~0.5 day)
Force per state from population x area modifiers; distribute regiments by unit
type weights (`options.military_unit_types`); passUnitLimits biome gates;
regiment nodes placed/merged near capitals (mergeable when same unit type).

Tests: large states have regiments; troop totals match force calc; merge respects unit rule.

#### C7 — Markers Generator (~1 day)
All ~17 placers: volcano, hot spring, water source, mine, bridge, inn,
lighthouse, waterfall, battlefield, dungeon, lake/sea/hill monster, sacred
mountain/forest/pines etc. Rule tables keyed on biomes/rivers/lakes/roads/burgs.

Tests: markers appear only under matching terrain conditions; valid cells; deterministic counts.

#### C8 — Zones Generator (~0.5 day)
Event zones as data blobs `{kind, cells}`: invasion, rebels, proselytism,
crusade, disease, disaster, eruption, avalanche. Anchors from burgs/biomes/
volcanoes; blob growth via adjacency BFS with kind-specific costs.

Tests: kinds sampled within weights; blobs non-empty; determinism.

#### C9 — Deferred Naming Pass (~0.5 day)
Rivers.specify (names from discharge/type via culture bases), lake naming +
height into Feature.name/lake_height (Lakes.getName/getHeight). Verify
markup_pack groups cover Features.specify defineGroup cases.

Tests: named rivers/lakes non-empty post-pass.


### ○ PENDING — Milestone D: Tail & Performance

| Step | Content | Effort |
|---|---|---|
| D1 | COA generator (heraldry description structs, pure data) | 1–2 days |
| D2 | Submap/resample with per-submap EdgePolicy | 1 day |
| D3 | Map-name generation + CLI statistics summary | 0.5 day |
| D4 | Performance pass: rayon parallelization of hot loops (per-lane seeded RNG streams for determinism), preallocation audit, profile resolve_depressions | 1–2 days |
| D5 | Full-pipeline determinism test: same seed → byte-identical output | 0.5 day |

---

### ✅ Phase 2 — Geometry Crate (fmg-geom) COMPLETE

New workspace member `crates/fmg-geom`: drawing-preparation geometry on
delaunator::Point, no simulation logic. Modules: clip.rs, area.rs,
simplify.rs, label.rs, contour.rs. features.rs delegates to fmg-geom.

### ✅ Phase 3 — Rendering (fmg-render, wgpu) COMPLETE

Terrain mesh, water bodies, borders, labels, icons, COA rendering, PNG export.
Offscreen-first wgpu renderer with Scene/Layer/DrawOp model, lyon tessellation.
All 196 tests green. Deferred items (text, COA, chrome) land in Phase 4.

### ◐ IN PROGRESS — Phase 4: UI (fmg-ui, egui)

**Architecture**: `fmg-app -> fmg-ui -> fmg-render -> fmg-core`

New crate `crates/fmg-ui`: owns eframe window, egui context, map viewport.
**CPU rasterizer** (`render_scene_cpu`) tessellates scene with lyon and
rasterizes directly to `RgbaImage` — bypasses wgpu entirely (avoids GPU
context conflicts with eframe's glow backend). Uploads as egui texture,
displays in viewport area with pan/zoom. egui panels overlay on top.
fmg-app manages generation thread; fmg-ui receives completed App.

| Step | Content | Status |
|---|---|---|
| P4-S1 | Crate skeleton + workspace wiring + Cargo.toml | done |
| P4-S2 | lib.rs: eframe App impl + panels + central viewport | done |
| P4-S3 | CPU rasterizer: lyon tessellation + edge-function rasterizer | done |
| P4-S4 | Layer toggle panel (visibility checkboxes, scene filtering) | done |
| P4-S5 | PNG export via File menu + rfd native dialog | done |
| P4-S6 | Cursor cell pick (index + height in status bar) | done |
| P4-S7 | Pan/zoom (drag + scroll wheel) | done |
| P4-S8 | Texture caching with dirty-flag rerender | done |
| P4-S9 | fmg-app `--window` flag integration | done |

**Remaining Phase 4 work:**
- P4-R4: Glyph atlas + text rendering (ab_glyph)
- P4-R5: COA emblem textures (heraldry data exists in core)
- P4-R6: Scalebar, compass rose, legend chrome
- P4-R7: Generation options dialog (modal egui)
- P4-R8: Entity editors (culture/state/province/religion/burg/military/zone/marker)
- P4-R9: Tool modes (terrain brush, river editing, border drag, burg placement)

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

1. Run `cargo test` to verify baseline (should be ~196 tests green)
2. Check `git log --oneline` for context
3. Test the `--window` flag: `cargo run -p fmg-app -- --window` to verify the CPU rasterizer displays the map
4. If map displays correctly, proceed to P4-R4 (glyph atlas) or deferred features
5. After each step: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`
5. Commit after each step with descriptive message
6. When Phase 4 core (S1-S8) is done, proceed to deferred features (R4-R10)

---

## File Corruption Warning

PowerShell here-string operations (`@'...'@` and `"..."`) corrupt Rust files
when they contain backticks or escaped quotes. ALWAYS use Write/Edit tools
for file modifications. If you must use PowerShell, use single-quoted
here-strings `@'...'@` and never embed backtick or escaped-quote sequences.

---

## Restoring Session

`opencode -s ses_fdb1cfdd0ffejcuayM5nnt4J69`
---

## Milestone D — IN PROGRESS (D0 + D5h complete, commits `f15fa00c..bc562b0a`)

| Step | Commit | Content |
|---|---|---|
| D0.1 | `f15fa00c` | get_adjective (19-rule table) + trim_vowels + verbatim VOWELS set |
| D0.2 | `c4b99381` | religion_naming.rs: full wordlists, approaches pool, types/namingMethods, generate_meaning, get_deity_name, exact generateReligionName dispatch |
| D0.3+4 | `0d21b01e` | Campaign entity; generate_campaigns + declare_wars (ongoing wars feed invasion zones); adjForms adjective titles; app passes options.calendar_year |
| D5h | `bc562b0a` | determinism harness (16-section FNV-1a) + three real bug fixes it caught |

### Bugs the harness caught on first run
1. `generate()` re-randomized seed every run (phase-1 TODO) - with_seed was
   silently ignored. Fixed: sentinel-only randomization.
2. routes/river generators iterated HashMaps whose per-process RandomState
   changed RNG draw order -> converted groupings to BTreeMap.
   NEW RULE (docs/determinism-and-rng.md rule 5): HashMap iteration must not
   influence generation order anywhere.
3. wild-province naming indexed burg_ids unguarded -> .get() fallback.

### Remaining Milestone D work
- D1 COA generator (table extraction script -> modules/coa/tables.rs,
  Coa struct + generate() decision tree, wiring into forms/burgs/provinces)
- D2 submap/resample (affine crop+zoom per ADR plan; terrain/porting/regen
  phases per submap.js)
- D3 map name + fmg-app --stats/--json + custom unit rosters via real
  passUnitLimits
- D4 benchmarks first (Instant ignored tests), then depressions optimization
  if warranted; rayon verified-safe loops only; preallocation audit;
  regiment quadtree merge
- D5 final gate: flip ignored full-scale determinism test into CI, write
  ADRs 15 (affine submaps) + 16 (campaign conflicts), single doc-count
  refresh, HANDOFF marks D complete

**End-to-end still green** at default scale (~12 cultures / 15 states /
~10k burgs / ~2k provinces; counts shift with each RNG-stream change).
### D1.1 status (commit this one)
tools/generate_coa_tables.ps1 extracts tinctures/typeMapping/ordinaries
(lined/straight/data)/positions.divisions/shields/charges(types/single/
semy/groups)/chargeData -> modules/coa/tables.rs (compiles; 220 charge
rows). KNOWN SCRIPT DEBT before re-running: duplicate Emit-NestedSub3
definition (last-wins works but should dedupe) and ChargeData struct
field line needs the 'static fix applied post-gen (two one-line edits).
Verify counts vs JS when regenerating: patterns=31, charges.types
conventional comment says 40, chargeData rows=220.
---

## Milestone D — COMPLETE

| Step | Content |
|---|---|
| D0 | get_adjective rules, faithful religion naming (religion_naming.rs), Campaign/wars model feeding invasion zones, adjective state titles |
| D5h | determinism harness: 16-section FNV-1a digests; caught seed-discard TODO + HashMap ordering + unguarded burg index |
| D1 | COA: tools/generate_coa_tables.ps1 -> tables.rs (verbatim heraldry data), generate_coa full decision tree, wiring through states->burgs->provinces kinship chain |
| D2 | submap.rs: affine crop+zoom, CellIndex spatial index, terrain+climate sampling verbatim, land-preserving smoothing, regenerated hydrology/biomes/routes/zones around ported cultures/states/burgs/provinces/military/markers; App::generate_submap |
| D3 | map-name base-draw fix, MilitaryUnit roster entity through real passUnitLimits, fmg-app --stats/--json/--cells CLI, FIXED missing state/burg names + capital burg entities |
| D4 | baseline 2.58s @100k release (target <=3s met single-threaded); deep optimization deferred per ADR-18 |
| D5 | full-scale determinism gate PASSED (byte-identical 100k output); ADRs 15-18 written |

**Next milestone per roadmap**: Phase 2 geometry crate (fmg-geom) or jump to
Phase 3 rendering — decision for the user. HANDOFF session-restoration notes
above still apply.
---

## Post-D Heightmap Fix (commit `71e9a829`)

Two JS-deviation bugs in the Range/Trough strokes were found and fixed:
the BFS frontier expansion tested `used != 0` (pushing VISITED cells)
instead of JS's `if (!used[i]) push`. Ridges never spread outward while
the queue ballooned with duplicates, and the prominence pass walked the
duplicated ridge. Also: pit FIFO used Vec::remove(0) (O(n^2)), and every
stroke allocated a fresh ~100KB used buffer plus queue vectors.

TemplateContext now owns reused used_scratch/queue_scratch buffers;
get_range fills a caller-owned Vec. Results @100k cells:
debug heightmap 906ms -> 425ms; release 98ms -> 57ms; lib test suite
8.0s -> 2.7s. Land fractions plausible 40-48%; full-scale determinism
gate re-verified byte-identical after the fix.

**Known output shift**: because the fix changes which cells ridges raise,
heightmaps (and everything downstream: river counts ~27k -> ~1.1k debug,
land fraction 52% -> ~41-48%) differ from pre-fix runs. This is the
bug-fix divergence the user approved; determinism per seed still holds.
---

## Phase 2 — fmg-geom crate COMPLETE (commits `ec9886a4`, `29559f8e`)

New workspace member `crates/fmg-geom`: drawing-preparation geometry on
delaunator::Point, no simulation logic. Modules:

| Module | Contents | JS source |
|---|---|---|
| clip.rs | clip_polygon_to_rect[_secure] (S-H, JS bit pass order L,R,B,T, secure duplicate crossings), clip_line_string (Cohen-Sutherland polyline -> open rings) | lineclip.min.js polygonclip/lineclip via commonUtils.clipPoly; resample.js |
| area.rs | shoelace polygon_area | d3.polygonArea / features.js inline |
| simplify.rs | iterative Douglas-Peucker, squared tolerance | libs/simplify.js (Agafonkin) |
| label.rs | pole_of_inaccessibility[_multi]: grid sample + refinement queue, holes supported | libs/polylabel.min.js (Mapbox) via measurers.js polylabel([points], 1.0) |
| contour.rs | marching squares w/ interpolated crossings, deterministic saddles | NEW - renderer capability |

features.rs clip_poly + polygon_area now DELEGATE to fmg-geom (outputs
identical; full-scale determinism gate passed after delegation).
lib.rs carries the authoritative JS parity mapping table.
fmg-app gained --seed <hex64> and --cells flags for reproducible runs.

**Known local-state note**: app.rs default desired_cell_count is currently
set to 1_000_000 in the working tree (user experiment); docs/HANDOFF
assume 100k unless overridden. Restore or parameterize before Phase 3.

### Remaining fmg-geom follow-ons
- Wire province/state label poles through pole_of_inaccessibility_multi
  (needs per-province cell outlines via connect_vertices)
- Ocean depth-band contours: feed grid heights through marching_squares
  at thresholds for the renderer's layered ocean

---

## Phase 3 - fmg-render (wgpu) - IN PROGRESS

Tech decision: faithful layered-map rendering on wgpu. The JS original is an ordered ~30-layer SVG stack; we reproduce that z-order with GPU tessellated fills/strokes. Offscreen-first: every step renders to a texture exportable as PNG; windowed presentation lands with Phase 4 UI.

| Step | Content |
|---|---|
| R1 | crate skeleton: offscreen device + clear pass + PNG readback proof |
| R2 | Scene model (ordered layers of Fill/Stroke ops) + lyon fill/stroke tessellation |
| R3 | heightmap band polygons -> filled terrain layers (draw-heightmap port) |
| R4 | ocean base rect + E1 chains strokes + coastline strokes + lake fills by group |
| R5 | state body/halo fills from cell outlines; state/province border strokes |
| R6 | river polyline strokes (discharge width); roads solid / trails thin / searoutes dashed |
| R7 | burg dots/icons + marker glyphs + military regiment blocks |
| R8 | text pipeline (glyph atlas, ab_glyph) -> state curved labels + burg labels |
| R9 | COA emblem textures, scalebar/compass chrome |
| R10 | determinism policy: same-device byte parity test for full frame |

Determinism note: byte parity holds per-device/driver (no cross-vendor GPU guarantee); harness pins a reduced-scale pair plus a golden PNG hash regenerated only when rendering code changes intentionally.
---

## Milestone E — Pre-render data completion (commits `dbd64300..2da928cb`)

| Step | Commit | Content |
|---|---|---|
| E0 | (folded) | desired_cell_count default restored to 100k; --cells overrides |
| E2 | `dbd64300` | color_index on State/Province/Culture; greedy neighbor-safe assignment; provinces inherit; cultures round-robin |
| E1 | `d5b56b2c` | modules/ocean_layers.rs: compute_chains(grid, limits) — band walk + relax filter + secure clip |
| E3 | `952498d4` | refine_province_poles: boundary-ring walk -> polylabel(20) -> snap to member cell |
| E4 | `17112d18` | Note entity + pack.notes; isolated child RNG ("notes" tag) so geometry digests unaffected; producers for 12 marker types + capitals |
| E5 | `2da928cb` | ordinal/abbreviate utils with JS formula quirks preserved; resample divergence documented |

**Verification**: full-scale determinism gate PASSED post-E (byte-identical
100k digests). All suites green.

**Phase 3 rendering is unblocked.**
---

## Phase 3 — fmg-render (wgpu) — CORE RENDERING COMPLETE

Commits `d351d202..940b417a`. All 196 tests green.

| Step | Commit | Content |
|---|---|---|
| R1 | `d351d202` | offscreen wgpu device + clear pass + PNG readback (sRGB-correct) |
| R2 | `4d483162` | Scene/Layer/DrawOp model + lyon fill/stroke tessellation + flat-color pipeline |
| R3 | `cf151cd4` | terrain band layers from grid heights (natural palette gradient) |
| R4 | `fb34dbc3` | map scene assembly: ocean base + terrain + lake fills |
| R5+R6 | `4304454e` | state body fills, borders, rivers, routes, burgs |
| R8-lite | `940b417a` | text placeholder ops + state label positions |

**Remaining for full visual parity:** R9 COA emblem textures + scalebar/compass
(low priority), glyph atlas for actual text rendering (Phase 4 UI concern),
and R10 same-device byte parity test.

**Determinism policy**: per-device byte parity holds; cross-vendor NOT
guaranteed. Golden PNG hashes regenerated only on intentional changes.

### Key architecture notes
- fmg-render depends on fmg-core (not vice versa)
- Scene model is pure data: Vec<Layer> of Fill/Stroke/Text ops
- lyon_tessellation converts paths to triangles; single draw_indexed call
- sRGB-to-linear conversion applied to all colors matching UnormSrgb target
- DrawOp::Text carries placement data; glyph rasterization deferred to Phase 4
---

## Phase 3 Completion Notes

**PNG export**: `Renderer::encode_png(&RgbaImage) -> Vec<u8>` produces
standard PNG bytes from any rendered frame.

**Determinism**: same-device, same-seed renders produce byte-identical
frames (verified by `same_seed_same_scene_deterministic` test).
Cross-vendor GPU parity is NOT guaranteed; golden hashes are per-device.

### Deferred to Phase 4 (UI)
- Glyph atlas / text rendering (`DrawOp::Text` carries placement data)
- COA emblem textures (heraldry data exists in core, needs rasterizer)
- Scalebar / compass rose / legend chrome
- Interactive windowed mode (wgpu surface + swap chain)

### Remaining low-priority items
- Relief texture icons on terrain (JS draw-relief-icons.js)
- Temperature/precipitation overlay layers (data exists in grid.climate)