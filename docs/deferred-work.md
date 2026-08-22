# Deferred Work Registry

Everything consciously left out of scope, where it belongs, and why.

## Rendering-bound items (Phase 3+ crates)

| Item | JS source | Notes |
|---|---|---|
| Route point-resampled polylines | `routes-generator.js getPoints/preparePointsArray` | Core stores ordered `cell_path`; geometry lives in future `fmg-geom` |
| Province/state poles of inaccessibility | `Provinces.getPoles`, `BurgsAndStates.getPoles` | Province `pole_cell` currently = anchor cell; true polylabel needs geometry crate |
| Zone hatched fills/colors, marker glyphs | zones/markers config `color`, `icon` emoji | Entities carry stable string keys only |
| Burg x/y jitter offsets, edge-anchored port points | `specifyBurgs` | Positions derivable from cells; pixel-space work is renderer's |
| State/province/burg colors & palettes | `assignColors` etc. | Renderer keys off stable ids |

## Data simplifications awaiting extraction passes

| Item | Current state | Target |
|---|---|---|
| Religion names/deities | Culture-base short words + suffix heuristics | Full JS `approach`/wordlists + `generateReligionName` methods (D0) |
| State adjective titles | `"Form of Name"` always | `getAdjective` + `adjForms` list → `"Ravian Empire"` (D0) |
| COA heraldry | Not started | D1 with table-extraction tooling |
| Notes/legends for markers/zones | Absent | Phase 5 persistence format |
| Regiment quadtree merge | One regiment per platoon node, sub-threshold dropped | D4 |

## Performance debt

| Item | Status |
|---|---|
| `resolve_depressions` ~18s at 100k cells | Profile/optimize in D4 |
| Hot loops single-threaded | D4 rayon with per-lane seeded streams |
| Preallocation audit | D4 |

## Editor-only behaviors intentionally not ported to core

Locked-entity regeneration (`regenerate=true` paths), manual editing hooks,
and UI dialogs belong to the future UI milestone; core exposes pure generate
functions instead.
