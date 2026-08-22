# Routes Algorithm

Source: `routes_generator.rs`; JS: `routes-generator.js`. Fully
deterministic — no RNG draws.

## Grouping

Burgs bucketed by: land feature (all burgs, capitals), and by port water
body (ports only).

## Urquhart pruning

For each group, Delaunay-triangulate the burgs' **cell centers** (delaunator)
and drop each triangle's longest edge:

```text
longest = argmax of the three squared edge lengths
removed[max(edge_slot, halfedges[edge_slot])] = true   // hull sentinel:
                                                       // delaunator uses usize::MAX where JS uses -1!
emit e where halfedges[e]==usize::MAX || e > halfedges[e], unless removed
```

Groups with <3 points connect pairwise directly.

## Pathfinding

Dijkstra over pack-cell adjacency with early exit into the target neighbor
(JS `findPath` semantics). Cost evaluators:

```text
LAND  (JS getLandPathCost):
  water -> INF; habitability 0 -> INF
  dist2 × (1 + max(100-hab,0)/1000) × (1 + max(h-25,25)/25)
        × (existing-corridor ? 0.5 : 1) × (burg ? 1 : 3)

WATER (JS getWaterPathCost):
  land -> INF; sea temp < -4 °C -> INF
  dist2 × depth_modifier(coast_distance) × corridor ? 0.5 : 1
  depth: -1→1.0  -2→1.8  -3→4.0  -4→6.0  else→8.0
```

Corridor reuse: every emitted segment registers its consecutive cell pairs;
later paths cross them at half cost, so networks merge onto shared roads.

## Segmentation

A finished path is split wherever it steps onto an already-registered pair;
each run becomes its own Route (`split_segments`). Fragments <2 cells drop.

## Outputs

`Route {kind: Road|Trail|Searoute, feature_id, cell_path, burgs}` plus
`road_flags[cell] = true` along segments (consumed by markers, religions,
military, zones). Link maps are renderer territory.
