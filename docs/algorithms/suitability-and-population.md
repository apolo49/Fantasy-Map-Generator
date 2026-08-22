# Suitability & Population

Source: `cultural.rs` (`rank_cells`); JS: `burgs-and-states.js rankCells`.

## Inputs

Biome habitability, river fluxes, coast proximity, heights, polygon areas.

## Formulas

```text
suitability[c] = clamp( habitability
                      + river_flux_bonus
                      + coast/harbor_bonus
                      - elevation_penalty, 0, .. ) / 5

rural_population[c] = suitability × area / mean(area)     // land only
```

Flux normalization references the median of positive flux values (f32 →
f64 math internally).

## Side responsibility: column sizing

`rank_cells` also guarantees late-stage per-cell columns exist at
`pack.cells.len()`:

```rust
ensure_column_len(&mut culture_ids,  n, 0u32)
ensure_column_len(&mut burg_ids,     n, 0u32)
ensure_column_len(&mut state_ids,    n, 0i16)
ensure_column_len(&mut province_ids, n, 0u32)
ensure_column_len(&mut religion_ids, n, 0u32)
ensure_column_len(&mut road_flags,   n, false)
```

This killed a whole bug class (copy_from_slice panics, silent writes into
empty vecs — ADR-12).
