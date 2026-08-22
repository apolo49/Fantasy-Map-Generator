# Pipeline Overview

`App::generate()` (crates/fmg-core/src/app.rs) executes the stages below in
exactly this order. The order was verified line-by-line against `main.js`
(ADR-11); stage boundaries may bundle JS sub-calls but never reorder them.

| # | Stage | Module (Rust) | JS source | Consumes → Produces |
|---|---|---|---|---|
| 1 | Grid generation | `graph::Grid::new` | main.js grid setup | seed+options → coarse Voronoi + EdgePolicy poles |
| 2 | Heightmap | `heightmap::modify` (+ template/mask ops) | heightmap-generator.js | grid → populated heights (~50% land) |
| 3 | Grid markup & features | `climate` pre-steps, `features::markup_grid` | main.js + features.js | heights → feature ids, coast rings |
| 4 | Climate simulation | `climate::simulate` | n/a (our physics upgrade) | grid+calendar+coordinates → monthly temp/precip/pressure/winds |
| 5 | Regraph | `regraph::regraph` | main.js pack build | grid → dense Pack graph |
| 6 | Pack markup | `markup_pack::markup_pack` | features.js markupPack | pack → features, havens, outlines, groups |
| 7 | Lakes | `lakes::{assign_lake_heights,detect_close_lakes,define_climate_data}` | lakes.js | features → lake closures, heights, climate coupling |
| 8 | Rivers | `river_generator::generate_rivers` | river-generator.js | pack → depressions resolved, flux, river polylines, downcutting |
| 9 | Biomes | `biomes::assign_biomes` | biomes-data.js matrix | climate+rivers → biome_ids |
| 10 | rank_cells | `cultural::rank_cells` | burgs-and-states.js rankCells | biomes+flux+coast → suitability, rural population; sizes id columns |
| 11 | Cultures | `cultures_generator::generate_cultures` | cultures-generator.js | suitability → culture centers + expansion over land |
| 12 | Burgs & States | `burgs_and_states::generate_burgs_and_states` | burgs-and-states.js generate | capitals, towns, state expansion, normalization, ports/population, statistics, diplomacy |
| 13 | Routes | `routes_generator::generate_routes` | routes-generator.js | burgs → roads/trails/searoutes, road_flags |
| 14 | Religions | `religions_generator::generate_religions` | religions-generator.js | cultures/burgs → folk+organized faiths expanded over cells |
| 15 | State forms | `burgs_and_states::define_state_forms` | defineStateForms | stats+religions → form/form_name/full_name (theocracy live) |
| 16 | Provinces | `provinces_generator::generate_provinces` | provinces-generator.js | states+burgs → provinces, wild colonies |
| — | Province poles | *deferred* | Provinces.getPoles | fmg-geom (Phase 2) |
| 17 | Burg features | `burgs_and_states::define_burg_features` | defineBurgFeatures | population+forms → citadel/walls/plaza/temple/shanty flags |
| 18 | River/lake naming | `naming::{specify_rivers,name_lakes}` | Rivers.specify, Lakes.getName | culture bases → proper names |
| 19 | Military | `military_generator::generate_military` | military-generator.js | stats+diplomacy → regiments |
| 20 | Markers | `markers_generator::generate_markers` | markers-generator.js | everything above → POIs |
| 21 | Zones | `zones_generator::generate_zones` | zones-generator.js | borders/religions/cities → event blobs |

Stage docs: [terrain](terrain-stages.md) · [climate](climate-stages.md) ·
[hydrology](hydrology-stages.md) ·
[cultural early](cultural-stages-early.md) ·
[cultural late](cultural-stages-late.md) · [tail](tail-stages.md)
