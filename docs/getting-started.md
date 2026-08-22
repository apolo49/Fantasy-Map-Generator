# Getting Started

## Prerequisites

- Rust stable (2021 edition), `cargo` on PATH
- No other system dependencies — `fmg-core` deliberately depends only on
  `delaunator`, `rand`, `log`, and `thiserror`

## Build & run

```sh
cargo build --release          # workspace: fmg-core lib + fmg-app bin
cargo run -p fmg-app --release # generates one full map with the default seed
```

A successful run logs stage-by-stage progress, e.g.:

```text
Map generation started
Pack ready ... N cells, M rivers
routes generated: ~11600
religions generated: 18
Cultural layer done ...
regiments generated: ~17000
markers generated: ~900
zones generated: ~14
Map generation finished in ~1.5s (release)
```

Exact counts vary with the seed.

## Tests

```sh
cargo test                    # all crates
cargo test -p fmg-core --lib  # library unit tests only
```

Tests are structural (invariants over generated data with fixed seeds), not
bit-exact JS parity — see `decisions/decisions.md` ADR-6.

## Lints

The project is held to zero-warning standards:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

## What one map contains

Given a single 32-byte seed the pipeline produces, on default options
(~100k-cell graph):

| Artifact | Typical count | Produced by |
|---|---|---|
| Grid cells (coarse Voronoi) | ~100,000 | `graph.rs` |
| Pack cells (densified) | ~60–65,000 | `modules/regraph.rs` |
| Land features / islands / lakes | dozens | `modules/features.rs`, `lakes.rs` |
| Rivers (polylines + discharge) | ~20,000 | `modules/river_generator.rs` |
| Cultures | 12 | `cultures_generator.rs` |
| States | 15 | `burgs_and_states.rs` |
| Burgs (capitals + towns) | ~9,000 | `burgs_and_states.rs` |
| Routes (roads/trails/searoutes) | ~11,600 | `routes_generator.rs` |
| Religions | 12 folk + 6 non-folk | `religions_generator.rs` |
| Provinces | ~2,000 | `provinces_generator.rs` |
| Regiments | ~17,000 | `military_generator.rs` |
| Markers (POIs) | ~900 | `markers_generator.rs` |
| Event zones | ~14 | `zones_generator.rs` |

Rendering does not exist yet (Phase 3); output today is logged statistics
and the populated `Pack` data structures.

## Choosing a different map

`App::new(seed)` / re-seeding regenerates everything deterministically — see
[determinism-and-rng](determinism-and-rng.md). Options are documented in
[options-reference](reference/options-reference.md).
