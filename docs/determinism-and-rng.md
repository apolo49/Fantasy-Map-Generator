# Determinism & RNG Discipline

## Seeding

- `App` owns one `StdRng` seeded from 32 user-provided bytes
  (`StdRng::from_seed(self.state.seed)`); every generator receives
  `&mut StdRng` and draws sequentially.
- There is exactly **one RNG stream**. Any change to the number/order of
  draws in an upstream stage shifts all downstream outputs — this happened
  intentionally at C4-prep and is recorded in HANDOFF.

## Rules for staying deterministic

1. Never use thread-local/global randomness (`rand::thread_rng`, `random()`).
2. Never add a draw without accepting that hashes of downstream stages change.
3. Sorts must be total: tie-break by cell index (JS unstable sorts are a known
   divergence source — ADR-5).
4. No parallel iteration over draw-performing loops (rayon lands only with
   per-lane pre-seeded streams, Milestone D4).
5. No HashMap iteration order may influence generation order — collect into
   sorted Vecs or BTreeMaps first.

## Verification plan

Milestone D5 adds: run full pipeline twice with the same seed → hash the key
per-cell columns (`heights`, `state_ids`, `culture_ids`, `province_ids`,
`river_fluxes`, …) → assert identical; assert different seeds diverge.

## Known RNG-shift events

| When | Cause |
|---|---|
| C4-prep (`61db583f`) | forms/burg-features split out of `generate_burgs_and_states`; specify_burgs population formula changed to JS-exact |
| C7/C8/C9 additions | new stages appended after existing ones — earlier artifacts unaffected |

Downstream-count changes after these commits are expected, not bugs.
