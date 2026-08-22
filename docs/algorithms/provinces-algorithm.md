# Provinces Algorithm

Source: `provinces_generator.rs`; JS: `provinces-generator.js`.

## Max growth budget

```text
ratio >= 100 → 1000
else         = gauss(20, 5, [5,100]) × sqrt(provinces_ratio)   // default 20
```

## Seeding (per state)

- Candidates: burgs of the state with unclaimed cells; sorted by population
  (capitals effectively first via earlier ordering)
- count = clamp(ceil(candidates × ratio/100), 2, candidates); states with <2
  candidates get none yet
- Name: 50% burg name, else culture-base state-style name; form pool picked
  per government form with +10 weight bump on reuse (diversification)

## Expansion

Multi-source priority flood from province centers:

```text
step cost by height band: >=70→100, >=50→30, land→10, water→100
land restricted to same state; deep ocean (coast != WATER_COAST) blocks
province assigned to LAND cells only
```

## Border justification

Single pass: a non-burg cell flips to the most common adjacent foreign
province when it has ≥2 adversary neighbors, ≤2 buddies, and buddies <
adversary max — softening ragged edges exactly like JS.

## Wild & colonial provinces

Loop until no state cell lacks a province:

1. Anchor = first burg cell in the leftovers, else first leftover
2. Growth costs favor own-state land (3) > foreign land (20), coastal water
   (10) > ocean (30)
3. Colony when no within-state land route from capital (`is_passable_within_
   state` BFS) → "New {state}" naming at P(0.8)
4. Forms: Island / Islands / Colony / weighted Wild table

## Stats roll-up

Area Σpolygon_areas and population Σrural + 10×burg populations per
province. `pole_cell` remains the anchor until fmg-geom provides true poles.
