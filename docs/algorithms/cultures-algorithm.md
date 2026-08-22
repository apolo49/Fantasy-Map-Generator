# Cultures Algorithm

Source: `cultures_generator.rs`; JS: `cultures-generator.js`.

## Archetype selection

`EUROPEAN_ARCHETYPES` table mirrors JS culture sets: each entry pins a name
(base index into the Markov chains), a probability weight, and typical
`CultureType`. Selection is weighted random with replacement until
`options.culture_count` (default 12).

## Center placement

Candidates = land cells ranked by suitability with random tie-noise;
iterative pick with minimum-distance rejection against already-placed
centers (brute force — few centers). Falls back to any unclaimed populated
cell when spacing starves.

## Type assignment

`assign_culture_type(pack, center_cell, rng)` reads biome + harbor context:

| Condition | Type |
|---|---|
| coastal share high | Naval |
| river-dominated | River |
| lake shore | Lake |
| steppe biomes (1–4) dominant | Nomadic |
| hunting biomes (5–9) | Hunting |
| highland | Highland |
| else | Generic |

Expansionism = type base rate × (1 + rng.random() × size_variety / 2).

## Expansion

Multi-source priority flood (BinaryHeap min-cost):

```text
cell_cost  = culture_cross_cost(type, neighbor_biome)   // type-specific table
total      = current + 10 + cell_cost / expansionism
```

Type nuances preserved from JS: Naval cheap along coasts/penalized inland,
Nomadic strong on open steppe but weak in forests/coasts, Hunting blocked
outside native biomes, Highland ignores mountains but pays elsewhere.

Every populated land cell ends assigned (`culture_ids[c] != 0`) — tested.
