# Enums Reference

## CultureType (`entities.rs`)
Generic (default) · Naval · River · Lake · Nomadic · Hunting · Highland
Drives expansion cross-costs (cultures), naval diplomacy/forms split,
military state modifiers.

## DiplomacyRelation
Neutral · Enemy · Rival · Suspicious · Friendly · Ally · Suzerain ·
Tributary. `as_str()` gives save-format strings. Tributary doubles as the
vassal proxy in monarchy "Marches/Dominion" specials.

## ReligionExpansion
Global · Culture · State. `as_str()` → `"global"/"culture"/"state"`.

## RouteKind
Road ("roads") · Trail ("trails") · Searoute ("searoutes").

## FeatureKind (`modules/features.rs`)
Ocean · Lake · Island (land variants) — derived by `from_markup(is_land,
touches_map_edge)`.

## FeatureGroup (pack-stage named classes)
Continent · Ocean · Sea · Gulf · Island · Isle · LakeIsland · Freshwater ·
Salt · Dry · Lava · Frozen · Sinkhole — assigned in `markup_pack`.

## Biome ids (`modules/biomes.rs`, consts)
0 Marine · 1 HotDesert · 2 ColdDesert · 3 Savanna · 4 Grassland ·
5 TropicalSeasonalForest · 6 TemperateDeciduousForest · 7 TropicalRainforest
· 8 TemperateRainforest · 9 Taiga · 10 Tundra · 11 Glacier · 12 Wetland

Numeric ids are load-bearing across modules (marker rules, military terrain
buckets, cultures types).
