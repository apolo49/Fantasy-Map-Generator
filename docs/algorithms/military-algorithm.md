# Military Algorithm

Source: `military_generator.rs`; JS: `military-generator.js` (lean form).

## Alert rate (per state)

```text
expansion_rate  = clamp(expansionism / Σexpn / (area / Σarea), 0.25, 4)
diplomacy_rate  = Enemy ? 1 : Rival ? .8 : Suspicious ? .5 : .1
neighbors_rate  = clamp(0.5 + Σ neighbor_calm, 0.3, 3)
alert           = clamp(expansion × diplomacy × neighbors, 0.1, 5)
```

## Platoons (rural cells)

For each owned cell with rural population:

```text
modifier = rural/100
   ÷2 non-dominant culture      (÷1.2 if Union form)
   ÷1.4 non-dominant religion   (÷2.2 if Theocracy form)
   ÷1.8 different landmass      (÷1.2 if Naval state type)
army = modifier × unit.rural_share × cell_terrain_mod × state_type_mod
troops = round(army × alert × 1000); dropped when < 1
```

## Tables

- Default roster: Levy(melee,.04) Archers(ranged,.02) Infantry(armored,.02)
  Cavalry(mounted,.01) Artillery(machinery,.005) — custom rosters land with
  the options dialog milestone
- Terrain buckets: nomadic biomes 1–4, wetland 7|8|9|12, highland h≥70;
  per-class modifiers match JS (`mounted=3.0` on steppe etc.)
- Naval units require a haven cell

## Regiment assembly

One regiment per platoon node (`Regiment{cell, troops, attack, defense}`);
attack factor per class (Cavalry×3, Artillery×5, Archers×2, default ×1.5)
with ±5% jitter. JS quadtree merge of nearby sub-threshold nodes is
deferred to D4.
