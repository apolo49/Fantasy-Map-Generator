# Naming Algorithms

Source: `naming.rs` (+ `modules/names/`, `modules/religion_naming.rs`,
`utils/string_utils.rs`); JS: `names-generator.js`, `languageUtils.js`,
`burgs-and-states.js`, `religions-generator.js`.

## Name bases

43 Markov chains extracted **verbatim** from JS by
`tools/generate_name_bases.ps1`. `NameGenerator::get_base_short(base, rng)`
samples a culture-flavored word; `get_state_name(seed_word, base, rng)`
builds longer state names with orthography rules.

## Adjectives (`string_utils::get_adjective`)

19-rule `adjectivizationRules` table walked in order; each rule has a
probability gate and suffix/shape condition (guo/orszag/stan/land/que,
bare-vowel endings, os/es roots, probabilistic -ese/-ian, 6-letter `-ish`,
≤7-letter `-an`). `trim_vowels(s, min=3)` uses the verbatim VOWELS set.
Feeds campaign names and adjective state titles.

## Religion names (`religion_naming.rs`)

Full JS machinery: seven verbatim wordlists (number/being/adjective/color/
animal/genitive/theGenitive), the weighted `approach` pool expanded to a
uniform array, `generate_meaning()` composition, deity =
`"{culture}, The {meaning}"`, per-form type nouns (`types[form]`), and
per-religion-type method pools (`namingMethods`) dispatched exactly as
`generateReligionName`, returning `(name, expansion)` pairs — Place→state,
Culture→culture, Supreme methods fall through on empty deities. State mode
degrades to global without a founding state.

## Rivers & lakes (`naming.rs`)

1. Basin root per river via memoized parent-chain walk (acyclic)
2. `name = culture-base word of the mouth cell`
3. Type noun: fork vs main × small vs big (small = below 15th-percentile
   length; fork = index%3==0 with distinct parent)
4. Freshwater lakes take a name from an adjacent land cell's culture base

## Campaigns & wars

Historical campaigns per state draw neighbor/culture-short names through
`get_adjective` + the weighted `wars` table; ongoing wars append a single
shared `Campaign{attacker, defender, end: None}` to both sides — invasion
zones anchor on those (see campaigns section in cultural-stages-early).

## State titles

`get_full_name` applies the `adjForms` branch: when the form noun is in the
adjective list and the name is single-word, the title becomes
`"{Adjective} {form}"` (e.g. `"Ravian Empire"`), else `"Form of Name"`.
