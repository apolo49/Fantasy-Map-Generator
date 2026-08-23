# Determinism & RNG Discipline

## Harness (D5h — active)

`crates/fmg-core/tests/determinism.rs` runs the full pipeline twice per seed
and compares 16 canonical FNV-1a section digests (grid/pack heights, biomes,
culture/state/province/religion/burg maps, roads, fluxes, rivers, routes,
burg/state names, markers, zones). Always-on tests run at reduced scale;
the full-scale gate sits behind `--ignored` until Milestone D5.

`App::with_seed(bytes)` / `App::with_desired_cells(n)` build reproducible runs.
Its first run caught three real defects (see "Caught by the harness").

## Seeding

- `App` owns one `StdRng` seeded from 32 user-provided bytes; every generator
  receives `&mut StdRng` and draws sequentially.
- `generate()` honors an explicit non-sentinel seed; `[0; 32]` rolls fresh
  entropy. (A phase-1 TODO previously re-randomized every run and silently
  discarded `with_seed` — fixed in D5h.)

## Rules for staying deterministic

1. Never use thread-local/global randomness (`rand::thread_rng`, `random()`).
2. Never add a draw without accepting that downstream hashes change.
3. Sorts must be total: tie-break by cell index (ADR-5).
4. No parallel iteration over draw-performing loops (rayon lands only with
   per-lane pre-seeded streams, Milestone D4).
5. **No `HashMap` iteration may influence generation order** — std's
   `RandomState` differs per process, so iteration order changes between runs.
   Use `BTreeMap`, sort keys first, or keep hash maps strictly lookup-only.
   (Violations found in routes/river generators were converted to `BTreeMap`
   during D5h.)
6. Index lookups on id columns must bounds-check via `.get()` when an entity
   could have been removed upstream.

## Verification plan

Milestone D5 flips the ignored full-scale test into CI and adds byte-level
serialization checks for cultural collections.

## Caught by the harness (D5h)

| Defect | Fix |
|---|---|
| `generate()` re-randomized seed each run (`TODO(phase-1)`) | respect explicit seeds; sentinel-only randomization |
| routes/rivers iterated HashMaps → RNG draw order varied per run | feature/burg groupings + river construction moved to `BTreeMap` |
| wild-province naming indexed `burg_ids` unguarded | `.get()` with culture-name fallback |

## Known RNG-shift events

| When | Cause |
|---|---|
| C4-prep (`61db583f`) | forms/burg-features split out of `generate_burgs_and_states`; JS-exact specify_burgs |
| C7/C8/C9 additions | new stages appended after existing ones |
| D0.2 (`c4b99381`) | religion naming replaced simplified roll with full method dispatch |
'| D0.3 (`0d21b01e`) | campaigns/wars stage inserted after statistics |
| Heightmap fix (`71e9a829`) | JS-deviation bug fix (inverted Range/Trough BFS expansion); approved output shift — per-seed determinism re-verified byte-identical at 100k |

Downstream-count changes after these commits are expected, not bugs.
