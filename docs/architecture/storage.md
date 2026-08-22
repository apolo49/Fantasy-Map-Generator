# SoA Storage

Both graphs store per-cell data as **structure-of-arrays** columns on
`GridCells` / `PackCells` rather than `Vec<Cell>` structs. This mirrors the
JS typed-array layout (`cells.h = new Uint8Array(...)`) 1:1, which keeps
ported loop code shape-compatible and cache-friendly for column sweeps.

## Column conventions

1. **Id semantics**: `0` means "none" for every entity id column
   (`culture_ids[0] == 0` is the neutral culture; `state_ids` are `i16` with
   `0 = neutral land`; entity Vecs reserve index 0 as an inert default).
2. **Column sizing**: regraph builds pack columns lazily. Any column owned by
   a later stage is sized by `cultural::ensure_column_len` during
   `rank_cells` so downstream stages can index freely — see decisions.md
   ADR-12 (the empty-column bug class).
3. **Numeric choices** (documented divergences):
   - fluxes/confluences: **f32** not Uint16 (no silent wrap at 65535)
   - suitability/population: f32
   - state ids: i16 (JS numbers), everything else u32/u8/i8 per range

## Full column tables

See [reference/grid-cells-columns.md](../reference/grid-cells-columns.md) and
[reference/pack-cells-columns.md](../reference/pack-cells-columns.md).

## Vertices

`Vertices` holds vertex `coordinates`, `member_cells` (cells sharing the
vertex) and `neighboring_vertices` — used by coastline walks
(`connect_vertices`) and outline tracing in `features.rs`/`markup_pack.rs`.
