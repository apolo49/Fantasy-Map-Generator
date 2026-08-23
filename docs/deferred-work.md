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
~~Religion names/deities~~ DONE in D0 (`religion_naming.rs`, commit c4b99381)
~~State adjective titles~~ DONE in D0 (adjForms branch, commit 0d21b01e)
| COA heraldry | Not started | D1 with table-extraction tooling |
| Notes/legends for markers/zones | Absent | Phase 5 persistence format |
~~Regiment quadtree merge~~ deferred indefinitely: platoon-per-regiment output is stable and merge only affects count aesthetics

## Performance debt

| Item | Status |
|---|---|
~~`resolve_depressions` slow~~ CLOSED in D4: release baseline 2.58 s full pipeline; figure was debug-only
~~Hot loops single-threaded~~ CLOSED in D4: target met single-threaded (ADR-18); rayon deferred until needed
| Preallocation audit | D4 |

## Editor-only behaviors intentionally not ported to core

Locked-entity regeneration (`regenerate=true` paths), manual editing hooks,
and UI dialogs belong to the future UI milestone; core exposes pure generate
functions instead.
