# Markers Rules Table

Source: `markers_generator.rs`; JS: `markers-generator.js`.

Quantity per rule: 0 when candidates < min, else
`ceil(candidates / each)` capped at candidates. Random extraction from the
pool; a cell claimed by any marker becomes occupied for later rules.

| # | type | min | each | Candidate predicate (pack columns) |
|---|------|-----|------|-------------------------------------|
| 1 | volcanoes | 10 | 500 | h ≥ 70 |
| 2 | hot-springs | 30 | 1200 | h > 50 ∧ culture ≠ 0 |
| 3 | water-sources | 1 | 1000 | h > 30 ∧ river ≠ 0 |
| 4 | mines | 1 | 15 | h > 47 ∧ burg ≠ 0 |
| 5 | bridges | 1 | 5 | burg ∧ not-land-coast ∧ burg.pop > 20 ∧ river ∧ flux > mean(flux) |
| 6 | inns | 1 | 10 | rural > 5 ∧ road ∧ road-neighbors ≥ 3 (crossroad proxy) |
| 7 | lighthouses | 1 | 2 | harbor-count > 6 ∧ water neighbor |
| 8 | waterfalls | 1 | 5 | river ∧ h ≥ 50 ∧ neighbor river with h < 40 |
| 9 | battlefields | 50 | 700 | state ≠ 0 ∧ rural > 2 ∧ 25 < h < 50 |
| 10 | dungeons | 30 | 200 | 0 < rural < 3 |
| 11 | lake-monsters | 2 | 10 | freshwater-lake feature cell |
| 12 | sea-monsters | 50 | 700 | ocean cell ∧ road-connected |
| 13 | hill-monsters | 30 | 600 | h ≥ 50 ∧ rural > 0 |
| 14 | sacred-mountains | 1 | 5 | h ≥ 70 ∧ cultured neighbor ∧ all neighbors < 60 |
| 15 | sacred-forests | 30 | 1000 | culture ∧ religion ∧ biome ∈ {6,8} |
| 16 | sacred-pineries | 30 | 800 | culture ∧ religion ∧ biome = 9 |
| 17 | sacred-palm-groves | 1 | 100 | culture ∧ religion ∧ biome = 1 ∧ rural > 1 |
| 18 | brigands | 50 | 100 | culture ∧ road |
| 19 | pirates | 40 | 300 | water ∧ road-connected |
| 20 | statues | 80 | 1200 | culture ∧ burg ∧ rural > 10 |
| 21 | ruins | 80 | 1200 | culture ∧ 20 ≤ h < 60 |
| 22 | libraries | 10 | 1200 | culture ∧ land ∧ road |
| 23 | circuses | 80 | 1000 | burg ∧ burg.pop > 20 |
| 24 | jousts | 5 | 500 | burg ∧ 5 < pop < 20 |
| 25 | fairs | 50 | 1000 | burg ∧ pop > 15 |
| 26 | canoes | 500 | 2000 | river ≠ 0 |
| 27 | migration | 20 | 1000 | land ∧ rural ≤ 2 |
| 28 | dances | 50 | 1000 | land ∧ rural > 2 |
| 29 | mirage | 10 | 400 | biome = 1 |
| 30 | caves | 60 | 1000 | h ≥ 50 ∧ rural > 0 |
| 31 | necropolises | 20 | 1000 | land ∧ habitability > 0 ∧ rural ≤ 3 |
| 32 | encounters | 10 | 600 | land ∧ rural > 1 |

Fantasy-only rules (portals/rifts/disturbed-burials) await a culture-set
toggle option and are omitted from the default table.
