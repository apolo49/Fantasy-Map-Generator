# Naming Algorithms

Source: `naming.rs` (+ `modules/names/`); JS: `names-generator.js`,
`river-generator.js specify`, `lakes.js getName`.

## Name bases

43 Markov chains extracted **verbatim** from JS by
`tools/generate_name_bases.ps1`. `NameGenerator::get_base_short(base, rng)`
samples a culture-flavored word; `get_state_name(seed_word, base, rng)`
builds longer state names with orthography rules.

## Rivers (`specify_rivers`)

1. Basin root per river via memoized parent-chain walk (acyclic)
2. `name = culture-base word of the mouth cell`
3. Type noun:

```text
small = length < 15th-percentile(lengths)
fork  = index % 3 == 0 && parent != 0 && parent != self   // JS each(3) proxy
fork? big {Fork} small {Branch}
main? big {River}   small {Creek 9, River 3, Brook 3, Stream 1}
```

## Lakes (`name_lakes`)

Freshwater lakes take a name from the first land neighbor's culture base.
Heights were already set by hydrology (`min shoreline − 0.1`).

## Deferred naming fidelity

- State adjective titles ("Ravian Empire") need `getAdjective` + `adjForms`
- Religion names/deities use simplified word choices vs the full JS method
tables
Both are scheduled in Milestone D0 via a table-extraction tool script.
