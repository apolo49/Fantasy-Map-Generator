# Religions Algorithm

Source: `religions_generator.rs`; JS: `religions-generator.js`.

## Folk layer

One Folk religion per culture, centered on the culture's center; expansion
mode = Culture.

## Organized / Cult / Heresy cores

- Desired count: `options.religions_number` (default 6)
- Spacing: `(graph_w + graph_h)/2/desired`; candidates = burgs sorted by
  population (suitability>2 cells fallback)
- Split after placement: cults = floor(rand(1..4)/10 × cores), heresies =
  floor(rand(0..3)/10 × cores), remainder organized

## Specification (per core)

| Field | Rule |
|---|---|
| form | weighted pool per type (`FORMS_*`, JS `forms`) |
| deity | culture-base short word; empty for Non-theism/Animism |
| expansion | roll 0–5 → State/State/Culture/Global… ; State degrades to Global without a state |
| expansionism | Folk 0 · Organized gauss(5,3,[0,10]) · Cult gauss(.5,.5,[0,5]) · Heresy gauss(1,.5,[0,5]) |
| name | Full JS method dispatch (generateReligionName port in religion_naming.rs): per-type namingMethods pools, types[form] nouns, Supreme fall-through; returns (name, expansion) pairs. See naming-algorithms.md. |

## Expansion

Priority flood per non-folk religion:

```text
culture_cost = 10 if different culture
state_cost   = 10 if different state
passage      = roads ? 1 : route ? biome_cost/3 : biome_cost
               water: road 50 else 500        // road_flags granularity
total        = cost + 10 + (culture+state+passage) / expansionism
cap          = cells/20 × growthRate(1.0)
```

Confinement: Culture mode stops at foreign culture cells; State mode at the
originating state's bounds (entry-state snapshot).

## Origins & center fixing

- Folk origins `[0]`
- Others: P(0.5) folk-of-culture parent when Culture mode, else BFS cluster
  (100/50/50 radius, max 2/3/4 religions) of older nearby faiths with folk
  fallback
- Centers that fell outside their claimed area move to the first owned cell;
  extinct folk faiths fall back to culture home
