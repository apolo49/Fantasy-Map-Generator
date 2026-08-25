# Architecture Decision Records

Immutable-in-spirit decisions; understand before changing.

## ADR-1 — Core/rendering decoupling
`fmg-core` depends only on delaunator/rand/log/thiserror. No colors, icons,
fonts, SVG, geometry-for-display. Renderer keys visuals off stable ids.
(Expanded by user directive into ADR-10.)

## ADR-2 — Holdridge-driven biomes
Priority: hard overrides → Holdridge zone → Köppen fallback → FMG matrix
floor. User explicitly chose climate-physics-primary over JS matrix-primary.

## ADR-3 — Pole cells are ordinary cells
Never forced to ocean. Heights emerge from templates; only border_flags is
special. Polar continents/ice/seas all possible.

## ADR-4 — Mean-monthly precipitation adapter
Climate stores monthly fields; consumers read `annual_precipitation_mm`
(mean-monthly scale) matching JS prec magnitude (~10–200) so ported
constants stay valid.

## ADR-5 — Deterministic sorts
`(key, cell_index)` tie-breaking replaces JS unstable sorts. Documented
divergence; required for D5 determinism testing.

## ADR-6 — Structural tests, not bit-exact parity
Fixed-seed invariant tests per module. User chose this over exact-JS-output
testing.

## ADR-7 — COA deferred to D1
Coats of arms stubbed out of the cultural layer entirely until Milestone D.

## ADR-8 — Diplomacy fully ported
Bilateral matrix incl Suzerain/Tributary (user confirmed full port).

## ADR-9 — Line power logarithmic formula
`0.0353·ln(cells)+0.4905` replaces the JS lookup table (user preference).

## ADR-10 — fmg-core is logic/data only
User directive. All rendering concepts live in graphical crates. Behavior
faithful; representation lean. See architecture/decoupling-rules.md.

## ADR-11 — JS pipeline order is authoritative
Stage order verified against main.js; bundling allowed, reordering not.
define_state_forms / define_burg_features were split out of
generate_burgs_and_states specifically to honor this.

## ADR-12 — Columns sized at rank_cells
All late-stage per-cell id columns are ensured at pack length during
rank_cells (`ensure_column_len`). Born from the copy_from_slice panic class.

## ADR-13 — Locals over half-built pack state
Stages must not read `pack.X` collections that are still local Vecs
(expand_states bug: silent zero-expansion). Signatures take what they need;
statistics run only after `pack.states = states`.

## ADR-14 — Documented divergences (lean representations)
- Route polylines/link maps → cell_path + road_flags
- Religion names/deities simplified pending D0 wordlist extraction
- State full names lack adjective forms pending D0
- Marker crossroads/connectivity approximated via road_flags
- Regiment quadtree merge deferred to D4
Each is recorded in deferred-work.md with its target milestone.

## ADR-15 — Submaps are affine crops of generation space
`generate_submap(rect)` uses translate+scale exactly like JS
ui/submap-tool.js (`(p-origin)*scale`). Geographic projections exist only in
the render layer; generation never reprojects.

## ADR-16 — Campaigns are the conflict source of record
`State.campaigns` holds historical campaigns and ongoing wars
(`end: None`, shared attacker/defender). Invasion zones anchor on ongoing
wars; hostile-diplomacy pairs remain only as a fallback when no war runs.

## ADR-17 — Determinism harness gates releases
tests/determinism.rs hashes 16 canonical sections; reduced-scale pair runs
in CI-style suites and the full-scale 100k gate must pass before any
milestone is declared complete (D5 verified at 2.58s release / identical
digests).

## ADR-18 — Performance targets met without deep optimization
D4 baseline: 2.58 s full pipeline at 100k cells (release, single thread),
within the ≤3 s target. The debug-only "18 s depressions" figure did not
reproduce in release; bucketed-queue rewrite and rayon fan-out are therefore
deferred until profiling shows a real regression.
## ADR-19 — Color indices and isolated note streams
State/Province/Culture colors are stored as palette INDICES (`color_index:
u8`), never CSS strings (extends ADR-10). Assignment is deterministic:
states use greedy fewest-neighbor selection with lowest-index tie-break;
provinces inherit their state index; cultures round-robin. JS's
`getRandomColor()` fallback is intentionally replaced.

Notes (`pack.notes`) generate on an ISOLATED child RNG stream
(`child_seed(map_seed, "notes")`), so legend content can change without
shifting geometry digests. The determinism harness enforces this.