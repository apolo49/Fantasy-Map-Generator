# Fantasy Map Generator — Rust Port Documentation

Complete documentation for **fmg-core** (headless simulation library) and
**fmg-app** (thin binary entry point), a faithful Rust rewrite of Azgaar's
Fantasy Map Generator.

## Reading order

### New users
1. [Getting started](getting-started.md) — build, run, seeds, what a map contains

### New developers
2. [Architecture: crate layout](architecture/crate-layout.md)
3. [Architecture: the two-graph model](architecture/two-graph-model.md)
4. [Architecture: decoupling rules](architecture/decoupling-rules.md)
5. [Architecture: SoA storage](architecture/storage.md)
6. [Pipeline overview](pipeline/overview.md) — then the per-domain stage docs
7. Algorithm deep-dives under `algorithms/` as needed per domain
8. Reference tables under `reference/` while reading code
9. [Decisions & divergences](decisions/decisions.md) — why things are the way they are
10. [Determinism & RNG](determinism-and-rng.md)

## Document map

| Area | Files |
|---|---|
| Getting started | `getting-started.md` |
| Architecture | `architecture/{crate-layout,two-graph-model,decoupling-rules,storage}.md` |
| Pipeline stages | `pipeline/{overview,terrain-stages,climate-stages,hydrology-stages,cultural-stages-early,cultural-stages-late,tail-stages}.md` |
| Algorithms | `algorithms/*.md` (14 domain deep-dives) |
| Reference | `reference/{entities,enums,grid-cells-columns,pack-cells-columns,options-reference,constants}.md` |
| Decisions | `decisions/decisions.md` |
| Cross-cutting | `determinism-and-rng.md`, `js-to-rust-mapping.md`, `deferred-work.md` |

The `crates/fmg-geom` workspace member holds Phase-2 drawing-prep
geometry (clip/simplify/polylabel/contour); its JS parity mapping table
lives in that crate's lib.rs docs.

## Source of truth

These documents describe code on branch `feature/rust`. The original
JavaScript lives beside this repository content (`modules/`, `utils/`,
`main.js`) and is reference-only — never executed by the Rust build.
`HANDOFF.md` at the repo root is the session-to-session digest; this folder
is the canonical deep reference.
