# Burgs & States Algorithm

Source: `burgs_and_states.rs`; JS: `burgs-and-states.js`.

## Capitals (`place_capitals`)

- Score = suitability × (0.5 + rng×0.5); filter suitability>0, land,
  cultured
- Count from `options.state_count`; spacing starts at
  `map_span()/2/count`, shrinks ×1.2 over ≤10 attempts
- `map_span()` derives real dimensions from the cell bounding box
  (placeholder 700 once produced zero towns — ADR-13)

## Towns (`place_towns`)

- Candidates: unburgged suitable land; score ×(0.5+rng)
- Auto count = candidates/5 (`burgs_auto`), else culture_count×50 cap
- Spacing loop halves until placed; jittered per-burg spacing

## State creation

Per capital: culture inherited, expansionism = rng×size_variety+1,
`state_type` = founding culture's `CultureType`, `center_cell` recorded.
Cell + burg id wired immediately.

## Expansion (`expand_states`)

Priority flood seeded at capitals:

```text
culture_cost    = same culture ? -9 : 100
population_cost = max(20 - suitability, 0)   // land only
biome_cost      = native ? 10 : movement_cost/10 (fallback 50)
total           = cost + 10 + max(0, sum)/expansionism
```

Growth capped by GROWTH_RATE=5000. Signature takes `(pack, &capital_cells,
&states)` explicitly — reading `pack.states` pre-assignment silently zeroed
the map once (ADR-13).

## Normalization

Enclaves ≤5 cells fully surrounded by one other state are absorbed.

## Ports & population (`specify_burgs`)

JS-exact rules:

```text
port = haven != 0 && grid_temp > 0 °C && water body cells > 1
       && ((capital && harbor > 0) || harbor == 1)
port stores the WATER BODY feature id; lone port per body de-assigned
population = max(suit/8 + burg_i/1000 + cell%100/1000, 0.1)
             × 1.3^capital × 1.3^port × gauss(2,3,[0.6,20],dp3)
burg_type  = Naval|Lake|Highland|River|Nomadic|Hunting|Generic (JS getType)
```

## Statistics (`collect_statistics`)

Per state: area Σpolygon_areas, rural/urban population sums, burgs_count,
neighbors set (includes neutral 0). Runs AFTER pack.states assignment.

## Diplomacy (`generate_diplomacy`)

Bilateral draws per ordered pair: Neutral .35 / Friendly .18 / Suspicious
.12 / Rival .12 / Enemy .08 / Ally .05 (+ Suzerain/Tributary variants in
enum for future use).
