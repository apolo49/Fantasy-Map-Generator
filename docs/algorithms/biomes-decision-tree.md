# Biomes Decision Tree

Source: `biomes.rs`; JS: biomes-data matrix + our physics upgrade (ADR-2).

Assignment priority per cell:

```text
1. Hard overrides
     water            -> Marine (id 0)
     T < -5 °C        -> Glacier (11)
     wetland rule     -> Wetland (12)
2. Holdridge zone table      (climate-driven; primary signal)
3. Köppen fallback           (when Holdridge yields nothing)
4. FMG matrix floor          (original JS temp/prec matrix as last resort)
```

## The 13 biomes

| id | Biome | id | Biome |
|----|-------|----|-------|
| 0 | Marine | 7 | Tropical rainforest |
| 1 | Hot desert | 8 | Temperate rainforest |
| 2 | Cold desert | 9 | Taiga |
| 3 | Savanna | 10 | Tundra |
| 4 | Grassland | 11 | Glacier |
| 5 | Tropical seasonal forest | 12 | Wetland |
| 6 | Temperate deciduous forest | | |

## Per-biome data table (`BIOMES: &[Biome]`)

Each entry carries `habitability: u8` and `movement_cost` — consumed by:

- `rank_cells` suitability
- routes land-cost evaluator (habitability 0 = impassable)
- religions/military passage & terrain logic
- necropolis/dungeon marker rules

## Moisture

`calculate_moisture` combines annual precipitation with river proximity
(flux bonus) before Holdridge lookup — the river bonus also feeds
suitability downstream.
