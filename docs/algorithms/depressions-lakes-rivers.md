# Depressions, Lakes & Rivers

Source: `lakes.rs`, `river_generator.rs`; JS: `lakes.js`,
`river-generator.js`.

## Depression resolution

`resolve_depressions` fills interior sinks via priority flood so every land
cell drains to an ocean. Costly step (~18 s @100k cells) — D4 optimization
target. `depression_resolution_steps` option bounds the effort.

## Lakes

1. **Closure detection** — flood-fill spill test: a basin is a lake iff no
   descent path reaches ocean below its rim.
2. **Heights** — surface = min shoreline height − `LAKE_ELEVATION_DELTA`
   (0.1).
3. **Climate coupling** — evaporation via Penman-style formula **clamped ≥0**
   (goes negative below ≈−13 °C — fixed bug); inflow from shore-cell
   precipitation; outlets registered for through-flow.

## Rivers

Generation order inside `generate_rivers`:

```text
alter_heights → resolve_depressions → drain_water sweep → define_rivers → downcut_rivers
```

- Drain sweep: cells processed height-descending; each passes flux downhill,
  accumulating `river_fluxes` (f32) and junction `confluence_fluxes`
- River spawn: flux threshold on suitable cells; main stem traced to mouth
  (water or map edge); tributaries attach via `parent_index`
- Widths: `width_km = ((offset / 1.5) ^ 1.8)` where offset combines stem
  length factor, capped flux width, and source width (JS constants kept)
- Downcutting: erosion lowers valley cells along courses, improving later
  route/terrain costs

## Naming (late)

Handled by `naming::specify_rivers` after cultures exist — see
[naming-algorithms](naming-algorithms.md).
