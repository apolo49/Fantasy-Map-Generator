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

## Range/Trough BFS (corrected)

`add_one_range`/`add_one_trough` grow ridges outward with a frontier
window over one shared buffer: level 0 is the ridge path from `get_range`,
each subsequent level appends only UNUSED neighbors (`if (!used[i]) push`
— JS semantics). An earlier port inverted this check, re-pushing visited
cells until the height decayed; fixed in commit 71e9a829 together with
scratch-buffer reuse on `TemplateContext` (no per-stroke allocations) and
a head-index FIFO for the pit blob (was `Vec::remove(0)`, O(n^2)).

Prominence walk: for every 6th ridge cell, descend `levels` steps choosing
the lowest neighbor; each step sets
`heights[min] = (heights[cur]*2 + heights[min]) / 3`.

## Interaction with EdgePolicy

Templates run on the wrapped/pole-aware graph; pole cells receive template
heights naturally (they may become polar land or sea — ADR-3).
