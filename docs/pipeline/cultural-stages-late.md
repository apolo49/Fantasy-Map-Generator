# Cultural Stages — Late (13–17)

## Routes (stage 13) — `routes_generator.rs`

Deterministic (no RNG). See
[algorithms/routes-algorithm.md](../algorithms/routes-algorithm.md) for the
Urquhart/Dijkstra/segmentation details.

## Religions (stage 14) — `religions_generator.rs`

Folk faith per culture; organized/cult/heresy cores at spacing-rejected
top-population burgs; hierarchical flood honoring expansion modes. Details:
[algorithms/religions-algorithm.md](../algorithms/religions-algorithm.md).

## State forms (stage 15) — `burgs_and_states::define_state_forms`

Standalone pipeline step (JS position: after religions). Full port:

- tiers from area statistics: `tier = min(floor(area/median×2.6), 4)`,
  capped to 3 below `empire_min` (top `ceil(n^0.4)-2`th area)
- theocracy when center religion expansion == State, or P(0.1) on
  Organized/Cult; anarchy roll `P(0.01 - tier/500)`
- naval vs generic tables by founding `CultureType`
- form nouns: monarchy tiers `[Duchy, Grand Duchy, Principality, Kingdom,
  Empire]` with Marches/Dominion overlord specials; weighted Republic/
  Union/Theocracy/Anarchy pools
- `full_name = "Form of Name"` until the adjective pass lands (deferred)

## Provinces (stage 16) — `provinces_generator.rs`

Details: [algorithms/provinces-algorithm.md](../algorithms/provinces-algorithm.md).

## Burg features (stage 17) — `define_burg_features`

Population-threshold flags exactly as JS:

```text
citadel = capital || pop>50&&P(.75) || pop>15&&P(.5) || P(.1)
plaza   = pop>20 || pop>10&&P(.8) || pop>4&&P(.7) || P(.6)
walls   = capital || pop>30 || pop>20&&P(.75) || pop>10&&P(.5) || P(.1)
shanty  = pop>60 || pop>40&&P(.75) || pop>20 && walls && P(.4)
temple  = (religion>0 && state.form=="Theocracy" && P(.5))
        || pop>50 || pop>35&&P(.75) || pop>20&&P(.5)
```

Runs AFTER provinces per JS order; temple rule consumes stage-15 forms and
stage-14 religion ids.
