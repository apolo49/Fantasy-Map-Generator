# Heightmap Algorithms

Source: `heightmap.rs`; JS: `heightmap-generator.js` +
`config/heightmap-template.js`.

## Templates

14 named templates transcribed **verbatim** (blob, volcano, highIsland,
lowIsland, continents, archipelago, mediterranean, peninsula, pangea, isthmus,
shattered, atoll, taklamakan, frigid). A template is an ordered list of
strokes; each stroke is one of:

| Op | Effect |
|---|---|
| Hill | radial height bump |
| Pit | depression |
| Range | line of hills with jittered spine |
| Trough | inverted range |
| Strait | carves a sea channel |
| Mask | multiplies existing heights by a smooth gradient |

## Formulas (each was a Milestone-A bug — see decisions.md ADR list)

```text
Hill/Range add:      h' = (h - 20) * m + 20        // multiply AFTER offset
Mask gradient:       smooth float interpolation    // not integer steps
Accumulation:        reads h value                  // never index-as-value
```

Land threshold is 20 everywhere (`SEA_LEVEL`), giving ≈50% land on
continent-class templates; `MIN_LAND_HEIGHT = 20` in biomes matches.

## Interaction with EdgePolicy

Templates run on the wrapped/pole-aware graph; pole cells receive template
heights naturally (they may become polar land or sea — ADR-3).
