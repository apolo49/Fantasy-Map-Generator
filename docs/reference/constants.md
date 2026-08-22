# Constants Reference

Cross-module magic numbers, their homes, and their JS counterparts.

## Sea & terrain

| Constant | Value | Location | JS |
|---|---|---|---|
| SEA_LEVEL | 20 | burgs_and_states, provinces_generator, routes_generator, naming, religions_generator, zones_generator (local consts) | h ≥ 20 land tests |
| MIN_LAND_HEIGHT | 20 | biomes.rs | same |

## Coast-distance rings (`modules/features.rs`) [JS cells.t]

| Constant | Value | Meaning |
|---|---|---|
| LAND_COAST | 1 | land touching water [t=1] |
| LANDLOCKED | 2 | second inland ring |
| DEEPER_LAND | 3 | third+ inland ring |
| UNMARKED | 0 | untouched interior |
| WATER_COAST | −1 | water touching land [t=−1] |
| DEEP_WATER | −2 | first offshore ring |
| DEEP_WATER_LIMIT | −10 | offshore floor |

Water depth buckets for route costs: −1→1.0, −2→1.8, −3→4.0, −4→6.0,
else 8.0 (routes_generator).

## Hydrology

| Constant | Value | Location |
|---|---|---|
| LAKE_ELEVATION_DELTA | 0.1 | lakes.rs surface drop below min shore |

## Cultural layer

| Constant | Value | Location | JS |
|---|---|---|---|
| GROWTH_RATE | 5000.0 f64 | expand_states cost cap | tuned equivalent |
| MIN_PASSABLE_SEA_TEMP | −4 °C | routes_generator sea lanes | same name |

## Route cost bands

See algorithms/routes-algorithm.md (habitability/height/corridor/burg
multipliers verbatim from JS).
