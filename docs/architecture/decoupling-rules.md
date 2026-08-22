# Decoupling Rules — fmg-core is logic/data only

User directive (ADR-10): **all rendering code and graphics code is absent
from `fmg-core`.** Core is only logic and data.

## Concrete rules

1. No pixel/point-resampled geometry: routes store `cell_path`, not polylines
   with interpolated vertices. Resampling belongs to the future `fmg-geom`.
2. No colors, gradients, hatching, emoji/icons, fonts. Entities that JS gave
   visual fields carry **stable string keys** instead
   (`Marker.icon = marker_type`), letting the renderer own glyph tables.
3. No DOM, no SVG, no notes HTML legends. Marker/zone "notes" are a Phase 5
   persistence concern.
4. No file IO in generators; `log` crate output only.
5. Behavior must remain entirely faithful to JS even where representation is
   leaner — fidelity of *decisions*, leanness of *form*.

## Consequences seen in practice

| JS construct | Core replacement |
|---|---|
| `route.points[[x,y,cell]...]` | `Route.cell_path: Vec<u32>` |
| `pack.cells.routes` link maps | `road_flags` column + routes' cell paths |
| zone `color: "url(#hatch1)"` | dropped; `zone_kind` keys renderer style |
| marker `icon: "🌋"` | `icon: "volcanoes"` key |
| burg x/y jitter | derivable from cell centers at render time |

Violations found by review should be filed against this ADR.
