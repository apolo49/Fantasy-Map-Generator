# Tail Stages (18–21)

## River & lake naming (stage 18) — `naming.rs`

- `specify_rivers`: memoized basin roots; name from mouth-cell culture base;
  type noun from JS `riverTypes` (fork vs main × small vs big; small =
  below 15th-percentile length; fork = index%3==0 with distinct parent)
- `name_lakes`: freshwater lakes take a name from an adjacent land cell's
  culture

## Military (stage 19) — `military_generator.rs`

Per-state alert = realized-expansionism × diplomacy-hostility × neighbor-
pressure (clamped 0.1–5). Rural cells raise platoons for the default roster
(Levy/Archers/Infantry/Cavalry/Artillery) with culture/religion/landmass
penalties (Union ÷1.2, Theocracy ÷2.2 variants), terrain buckets
(nomadic/wetland/highland modifier tables), naval shore requirement.
One regiment per surviving platoon node; JS quadtree merge deferred (D4).
Details: [algorithms/military-algorithm.md](../algorithms/military-algorithm.md).

## Markers (stage 20) — `markers_generator.rs`

32-rule table (`min`, `each`) with per-rule candidate predicates over pack
columns; quantity = `ceil(candidates/each)` gated by min; random extraction;
occupied-cell guard. Icons are stable string keys. Crossroads approximated
as road cells with ≥3 road neighbors. Full table:
[algorithms/markers-rules-table.md](../algorithms/markers-rules-table.md).

## Zones (stage 21) — `zones_generator.rs`

11 event kinds × gauss(expected, expected/2) counts; anchors per kind
(hostile borders via diplomacy proxy, heresy lands, burgs, peaks, highland
roads, faults, flood towns, open-sea coast); blob growth = mixed shift/pop
frontier under per-kind maxCells; used-cell guard prevents overlap. Kind
table: [algorithms/zones-kinds-table.md](../algorithms/zones-kinds-table.md).
