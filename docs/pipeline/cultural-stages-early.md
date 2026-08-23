# Cultural Stages — Early (9–12)

## Biomes (stage 9)

See [algorithms/biomes-decision-tree.md](../algorithms/biomes-decision-tree.md).

## rank_cells (stage 10) — `cultural.rs`

Per land cell:

```text
suitability = biome habitability
            + river flux bonus
            + coast/harbor bonus
            - elevation penalty        (normalized /5)
rural_population = suitability × area / mean(area)
```

Also sizes all late-stage id columns via `ensure_column_len`
(culture/burg/state/province/religion ids, road_flags) — ADR-12.

## Cultures (stage 11) — `cultures_generator.rs`

1. Archetype selection weighted by culture-set probabilities
   (`EUROPEAN_ARCHETYPES` table); each archetype pins a name-base index
2. Centers: top-suitability cells with min-distance rejection, biased random
3. Type assignment (`CultureType`) from biome+harbor rules; expansionism =
   type base × (1 + rng×size_variety/2)
4. BFS expansion with type-specific cross-costs (Naval cheap along coast,
   Nomadic on steppe biomes, Hunting blocked outside native biomes…)

## Burgs & States (stage 12) — `burgs_and_states.rs`

Sub-step order inside `generate_burgs_and_states`:

1. `place_capitals` — suitability-sorted cells, spacing rejection loop
   (spacing halves up to 10 attempts), count = `options.state_count`
2. Create states — one per capital: culture inherited from cell,
   expansionism = rng×size_variety+1, `state_type` = founding culture's type,
   `center_cell` recorded
3. `place_towns` — remaining suitable cells scored ×(0.5+rng), auto-count =
   candidates/5, spacing from real map span (`map_span()` bounding box —
   placeholder-span bug fixed at `6e0d7690`)
4. `expand_states(pack, &capital_cells, &states)` — priority-flood growth:
   cost = 10 + max(0, culture_cost + population_cost + biome_cost)/
   expansionism; GROWTH_RATE caps total. Takes locals explicitly (ADR-13).
5. `normalize_states` — enclaves <6 cells absorbed when fully surrounded
6. burg.state_id ← owning cell state
7. `specify_burgs` — JS-exact ports (warm haven + harbor-count rules,
   lone-port deassign), population formula with gauss(2,3,[0.6,20]),
   `get_burg_type` classification
8. `collect_statistics(&mut states, cells, burgs)` — area/rural/urban/
   burgs_count/neighbors (must run AFTER `pack.states` assignment — ADR-14)
9. `generate_diplomacy` — bilateral relations weighted
   Neutral .35/Friendly .18/Suspicious .12/Rival .12/Enemy .08/Ally .05

Forms (stage 15) and burg features (stage 17) run later — JS positions.

10. generate_campaigns - one historical campaign per neighbor (or the
    neutral fallback): adjective + weighted wars noun; gauss year bounds
    (start around year-100 +/- 150; end = start + gauss(4,5) within
    remaining years)
11. declare_wars - independent attackers holding a Rival declare when the
    defender is not stronger (area x expansionism gate vs gauss(1.6,.8));
    both sides record the same ongoing Campaign{end: None} and relations
    escalate to Enemy. Invasion zones anchor on these ongoing wars.
