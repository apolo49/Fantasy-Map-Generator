# Crate Layout

```
Cargo.toml              workspace root (release profile, shared deps)
crates/
  fmg-core/             simulation library — NO rendering, NO IO beyond logging
    src/
      lib.rs            module tree + decoupling doc
      app.rs            App/AppState: owns seed+RNG+options; runs the 13-stage pipeline
      graph.rs          Grid: jittered-lattice generation + Voronoi via delaunator
      cell.rs           GridCells + Vertices SoA storage
      pack.rs           PackCells SoA + River entity + cultural collections + Pack glue
      heightmap.rs      14 templates (verbatim from config/heightmap-template.js) +
                        Hill/Pit/Range/Trough/Strait/Mask operations
      edge_policy.rs    EdgePolicy {wrap_x, north_pole, south_pole} + distance helpers
      entities.rs       Culture/Burg/State/Province/Religion/Route/Regiment/Marker/Zone
                        + CultureType/DiplomacyRelation/ReligionExpansion/RouteKind enums
      options.rs        Options (world/UI knobs) + GenerationOptions (pipeline knobs)
      pipeline.rs       lakes/framing glue between climate and regraph
      climate/          physics-based monthly climate (see algorithms/climate-physics.md)
        mod.rs          ClimateField/Climate structs, simulate(), BFS dist-to-ocean
        calendar.rs     WorldCalendar — configurable orbital parameters (alien worlds)
        solar.rs        Cooper declination + Duffie-Beckman insolation
        circulation.rs  three-cell belts: ITCZ/trades/westerlies/polar easterlies
        humidity.rs     orographic precipitation engine, Magnus-Tetens saturation
        classification.rs Holdridge life zones, Köppen codes, ecotone margins
      modules/          one file per JS generator port (see pipeline docs)
        biomes.rs burgs_and_states.rs cultural.rs cultures_generator.rs features.rs
        lakes.rs markers_generator.rs markup_pack.rs military_generator.rs naming.rs
        provinces_generator.rs religions_generator.rs regraph.rs river_generator.rs
        routes_generator.rs voronoi.rs zones_generator.rs names/ (Markov chains)
      utils/            array_utils common_utils number_utils probability_utils
                        string_utils unit_utils
  fmg-geom/             drawing-prep geometry (Phase 2): clip (S-H rect +
                        polyline Cohen-Sutherland), area (shoelace),
                        simplify (Douglas-Peucker), label (polylabel w/
                        holes), contour (marching squares). Pure math on
                        delaunator::Point - no simulation, no IO.
  fmg-app/              thin main(): constructs App and calls generate()
tools/
  generate_name_bases.ps1   extracts Markov name bases verbatim from JS source
modules/, utils/, main.js  ORIGINAL JAVASCRIPT — reference only, never built
HANDOFF.md                 session digest for agents/continuity
docs/                      this documentation
```

## Dependency policy

`fmg-core` may depend on: `delaunator`, `rand`, `log`, `thiserror`,
`rayon` (landed in D4 under strict determinism rules), and `fmg-geom`.
Anything else needs an ADR.