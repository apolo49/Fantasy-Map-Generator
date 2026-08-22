# Zones Kinds Table

Source: `zones_generator.rs`; JS: `zones-generator.js`.

Counts per kind: `floor(gauss(quantity, quantity/2, [0,100]))` rolls.
Blob growth: mixed frontier (`P(0.4)` push-front else push-back) under the
per-kind maxCells range, blocked by a global used-cells guard.

| Kind | Qty | maxCells | Anchor pool | Blob domain |
|------|-----|----------|-------------|-------------|
| Invasion | 2.0 | 5–30 | defender border cell adjacent to a state that lists it Enemy/Rival (campaign proxy) | owned cells |
| Rebels | 1.5 | 10–30 | owned cell with foreign-state neighbor | owned cells |
| Proselytism | 1.6 | 10–30 | land cell whose religion differs from a neighbor's | land |
| Crusade | 1.6 | 20–40 | cell of any Heresy religion | unrestricted |
| Disease | 1.4 | 5–25 | burg cell | land |
| Disaster | 1.0 | 10–30 | burg cell | land |
| Eruption | 1.0 | 3–15 | peak h ≥ 70 | h ≥ 60 |
| Avalanche | 0.8 | 3–15 | highland road cell (h ≥ 50 ∧ road) | h ≥ 40 |
| Fault | 1.0 | 5–30 | h ≥ 70 | h ≥ 55 |
| Flood | 1.0 | 5–30 | big-river burg (h < 50, top flux band) | h < 50 |
| Tsunami | 1.0 | 10–30 | open-sea coastline (WATER_COAST, non-lake) | water |

## Naming

- Invasion: `{anchor-proper} {subtype}` from weighted JS table
  (Invasion 5 … Skirmishes 1)
- Crusade: `Crusade of {anchor-proper}`
- Others: `{anchor-proper} {Kind}`
Anchor proper = burg name else culture name at the anchor cell.

## Data shape

Zones are `{index, zone_kind, name, cells}` — fills/colors/hatching are
renderer concerns.
