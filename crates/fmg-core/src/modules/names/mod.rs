//! Procedural name generation (port of `modules/names-generator.js`).
//!
//! Names come from per-base Markov chains built over the embedded
//! example corpora: words are split into pseudo-syllables, transitions
//! record which syllable follows which ending letter, and generation
//! samples syllables until a word within the base's length window is
//! assembled. Post-processing applies the original's orthography rules
//! (no trailing apostrophes, controlled doubling, capitalization after
//! spaces/hyphens, `"ae"` folding).

use std::collections::HashMap;

use rand::Rng;
use rand::rngs::StdRng;

use crate::utils::probability_utils::{chance, random_choice};

mod name_bases;

pub use name_bases::{NAME_BASES, NameBase, VOWELS};

/// Whether a character counts as a vowel for suffix blending.
#[must_use]
pub fn is_vowel(letter: char) -> bool {
    VOWELS.contains(letter)
}

/// Transition table: ending letter (or word start) -> follower syllables.
type MarkovChain = HashMap<Option<char>, Vec<String>>;

/// Lazily-built chain bank over all embedded bases.
#[derive(Default)]
pub struct NameGenerator {
    chains: Vec<Option<MarkovChain>>,
}

impl NameGenerator {
    /// Empty generator; chains build on first use per base.
    #[must_use]
    pub fn new() -> Self {
        Self {
            chains: vec![None; NAME_BASES.len()],
        }
    }

    /// Look up a base by index, falling back to base 0 like the JS.
    #[must_use]
    pub fn base(&self, index: usize) -> &NameBase {
        NAME_BASES.get(index).unwrap_or(&NAME_BASES[0])
    }

    fn ensure_chain(&mut self, base_index: usize) -> &MarkovChain {
        if self.chains[base_index].is_none() {
            let corpus = NAME_BASES[base_index].corpus;
            self.chains[base_index] = Some(calculate_chain(corpus));
        }
        self.chains[base_index]
            .as_ref()
            .expect("chain was just built")
    }

    /// Generate one name from a base's Markov chain.
    ///
    /// # Arguments
    ///
    /// * `base_index` - Which [`NAME_BASES`] entry to sample
    /// * `min_length` / `max_length` - Overrides for the base defaults
    /// * `duplicate_exceptions` - Letters allowed to double; `None`
    ///   uses the base's own list
    pub fn get_base(
        &mut self,
        base_index: usize,
        min_length: Option<u8>,
        max_length: Option<u8>,
        duplicate_exceptions: Option<&str>,
        rng: &mut StdRng,
    ) -> String {
        if NAME_BASES.get(base_index).is_none() {
            log::warn!("Namebase {base_index} missing; using base 0");
        }
        let resolved_index = base_index.min(NAME_BASES.len().saturating_sub(1));
        let base = &NAME_BASES[resolved_index];
        let minimum = usize::from(min_length.unwrap_or(base.min_length));
        let maximum = usize::from(max_length.unwrap_or(base.max_length));
        let duplicate_letters = duplicate_exceptions.unwrap_or(base.duplicate_exceptions);

        let chain = self.ensure_chain(resolved_index);
        let Some(starting_syllables) = chain.get(&None) else {
            log::error!("Namebase {resolved_index} produced an empty chain");
            return String::from("ERROR");
        };

        // Assemble a raw lowercase word from sampled syllables.
        let mut word = String::new();
        let mut current = random_choice(rng, starting_syllables)
            .cloned()
            .unwrap_or_default();
        for _iteration in 0..20 {
            if current.is_empty() {
                if word.chars().count() < minimum {
                    word.clear();
                    current = random_choice(rng, starting_syllables)
                        .cloned()
                        .unwrap_or_default();
                    continue;
                }
                break;
            }
            let ending_letter = current.chars().last();
            if word.chars().count() + current.chars().count() > maximum {
                if word.chars().count() < minimum {
                    word.push_str(&current);
                }
                break;
            }
            let followers = chain
                .get(&ending_letter)
                .map_or(chain.get(&None), Some)
                .expect("chains always hold a start bucket");
            word.push_str(&current);
            current = random_choice(rng, followers).cloned().unwrap_or_default();
        }

        polish_word(&word, duplicate_letters, base.corpus, rng)
    }

    /// Short-form name: tightened length window.
    pub fn get_base_short(&mut self, base_index: usize, rng: &mut StdRng) -> String {
        let base = self.base(base_index);
        let min_length = base.min_length.saturating_sub(1);
        let max_length = base.max_length.saturating_sub(2).max(min_length);
        self.get_base(
            base_index,
            Some(min_length),
            Some(max_length),
            Some(""),
            rng,
        )
    }

    /// Derive a state/country name from a burg-style name.
    ///
    /// Port of `getState`: strips unsuitable endings, then appends a
    /// culture-flavoured suffix (`-ia`, `-land`, `-maa`, ...).
    pub fn get_state_name(
        &mut self,
        seed_name: &str,
        base_index: usize,
        rng: &mut StdRng,
    ) -> String {
        let mut name = seed_name.to_string();
        if name.contains(' ') {
            name =
                crate::utils::string_utils::capitalize_first(&name.replace(' ', "").to_lowercase());
        }
        if name.len() > 6 && name.ends_with("berg") {
            name.truncate(name.len() - 4);
        }
        if name.len() > 5 && name.ends_with("ton") {
            name.truncate(name.len() - 3);
        }
        match base_index {
            5 if ["sk", "ev", "ov"]
                .iter()
                .any(|ending| name.ends_with(ending)) =>
            {
                name.truncate(name.len() - 2);
            }
            12 => {
                // Japanese: end on any vowel or -u.
                let ends_vowel = name.chars().next_back().is_some_and(is_vowel);
                return if ends_vowel { name } else { format!("{name}u") };
            }
            18 => {
                if chance(0.4, rng) {
                    return match name.chars().next() {
                        Some(first) if is_vowel(first.to_ascii_lowercase()) => {
                            format!("Al{}", name.to_lowercase())
                        }
                        _ => format!("Al {name}"),
                    };
                }
            }
            _ => {}
        }

        // Fantasy bases take no suffix.
        if (33..42).contains(&base_index) {
            return name;
        }

        // Decide whether to shave a trailing vowel before suffixing.
        let final_two: Vec<char> = name.chars().rev().take(2).collect();
        if name.len() > 3 && final_two.first().is_some_and(|&c| is_vowel(c)) {
            let previous_also_vowel = final_two.get(1).is_some_and(|&c| is_vowel(c));
            if previous_also_vowel && chance(0.85, rng) {
                name.truncate(name.len() - 2);
            } else if chance(0.7, rng) {
                name.pop();
            } else {
                return name;
            }
        } else if chance(0.4, rng) {
            return name;
        }

        let suffix = pick_suffix(base_index, name.len(), rng);
        apply_suffix(name, suffix)
    }

    /// Title for the whole map, drawn from European-ish bases.
    pub fn get_map_name(&mut self, rng: &mut StdRng) -> String {
        let base_index = if chance(0.7, rng) {
            2
        } else if chance(0.5, rng) {
            rng.random_range(0..6) // JS rand(0,6) excludes 6
        } else {
            rng.random_range(0..31) // JS rand(0,31) excludes 31
        };
        let base = self.base(base_index);
        let min_length = base.min_length.saturating_sub(1);
        let max_length = base.max_length.saturating_sub(3).max(min_length);
        let base_name = self.get_base(
            base_index,
            Some(min_length),
            Some(max_length),
            Some(""),
            rng,
        );

        if chance(0.7, rng) {
            decorate_map_name(base_name, rng)
        } else {
            base_name
        }
    }
}

/// Split corpus names into pseudo-syllables and index follow-ups by
/// the preceding syllable's last letter.
///
/// Port of `calculateChain`. One JavaScript condition compares a
/// boolean against a character (always false) and is intentionally not
/// reproduced.
fn calculate_chain(corpus: &str) -> MarkovChain {
    let mut chain: MarkovChain = HashMap::new();
    for raw_name in corpus.split(',') {
        let name = raw_name.trim().to_lowercase();
        let characters: Vec<char> = name.chars().collect();
        let ascii_only = characters.iter().all(|c| c.is_ascii());

        // Position 0 with no previous letter mirrors the JS start at
        // index -1 (previous = "").
        let mut position: usize = 0;
        loop {
            if position >= characters.len() {
                break;
            }
            let previous = position
                .checked_sub(1)
                .and_then(|p| characters.get(p).copied());
            let mut syllable = String::new();
            let mut saw_vowel = false;
            let mut cursor = position;
            while cursor < characters.len() && syllable.chars().count() < 5 {
                let letter = characters[cursor];
                let next = characters.get(cursor + 1).copied();
                syllable.push(letter);
                if syllable == " " || syllable == "-" {
                    break;
                }
                if next.is_none_or(|n| n == ' ' || n == '-') {
                    break;
                }
                if is_vowel(letter) {
                    saw_vowel = true;
                }
                let diphthong_skips = |letter: char, next: char| {
                    (letter == 'y' && next == 'e')
                        || (ascii_only
                            && [('o', 'o'), ('e', 'e'), ('a', 'e'), ('c', 'h')]
                                .iter()
                                .any(|&(a, b)| (letter, next) == (a, b)))
                };
                if let Some(next_char) = next
                    && diphthong_skips(letter, next_char)
                {
                    cursor += 1;
                    continue;
                }
                if saw_vowel && characters.get(cursor + 2).is_some_and(|&far| is_vowel(far)) {
                    break;
                }
                cursor += 1;
            }

            chain.entry(previous).or_default().push(syllable.clone());
            if syllable.is_empty() {
                position += 1;
            } else {
                position += syllable.chars().count();
            }
        }
    }
    chain
}

/// Apply the JavaScript post-processing rules to a raw assembled word.
fn polish_word(raw_word: &str, duplicate_letters: &str, corpus: &str, rng: &mut StdRng) -> String {
    let mut word = raw_word.to_string();

    // No apostrophes/spaces/hyphens at the very end.
    if word.ends_with(['\'', ' ', '-']) {
        word.pop();
    }

    let letters: Vec<char> = word.chars().collect();
    let mut name = String::new();
    for (index, &letter) in letters.iter().enumerate() {
        let next_letter = letters.get(index + 1).copied();
        if next_letter == Some(letter) && !duplicate_letters.contains(letter) {
            continue; // doubled letter
        }
        if name.is_empty() {
            name.push(letter.to_ascii_uppercase());
            continue;
        }
        let previous = name.chars().next_back().expect("non-empty here");
        if previous == '-' && letter == ' ' {
            continue; // no space right after a hyphen
        }
        if previous == ' ' || previous == '-' {
            name.push(letter.to_ascii_uppercase());
            continue;
        }
        if letter == 'a' && next_letter == Some('e') {
            continue; // fold "ae"
        }
        if letters.get(index + 2) == Some(&letter) && next_letter == Some(letter) {
            continue; // no triple letters
        }
        name.push(letter);
    }

    // Merge single-letter parts back into one word.
    if name.split(' ').any(|part| part.chars().count() < 2) {
        name = name
            .split(' ')
            .enumerate()
            .map(|(part_index, part)| {
                if part_index == 0 {
                    part.to_string()
                } else {
                    part.to_lowercase()
                }
            })
            .collect::<Vec<_>>()
            .join("");
    }

    if name.chars().count() < 2 {
        // Degenerate assembly: fall back to a raw corpus example,
        // matching the JavaScript recovery path.
        let examples: Vec<&str> = corpus.split(',').collect();
        if let Some(example) = random_choice(rng, &examples) {
            return (*example).to_string();
        }
    }
    name
}

/// Culture-flavoured country-name suffix selection (JS table).
fn pick_suffix(base_index: usize, name_length: usize, rng: &mut StdRng) -> &'static str {
    let roll: f64 = rng.random();
    match base_index {
        3 | 4 | 13 if roll < 0.03 && name_length < 7 => "terra",
        2 if roll < 0.03 && name_length < 7 => "terre",
        0 if roll < 0.5 && name_length < 7 => "land",
        1 if roll < 0.4 && name_length < 7 => "land",
        6 if roll < 0.3 && name_length < 7 => "land",
        32 if roll < 0.1 && name_length < 7 => "land",
        7 if roll < 0.1 => "eia",
        9 if roll < 0.35 => "maa",
        15 if roll < 0.4 && name_length < 6 => "orszag",
        16 => {
            if roll < 0.6 {
                "yurt"
            } else {
                "eli"
            }
        }
        10 => "guk",
        11 => " Guo",
        14 if roll < 0.5 && name_length < 6 => "tlan",
        14 => "co",
        17 | 18 if roll < 0.8 => "a",
        _ => "ia",
    }
}

/// Blend a suffix onto a stem without producing awkward repeats.
fn apply_suffix(mut name: String, suffix: &str) -> String {
    if name.ends_with(suffix) {
        return name;
    }
    let Some(first_suffix_letter) = suffix.chars().next() else {
        return name;
    };
    if name.ends_with(first_suffix_letter) {
        name.pop();
    }
    let last_two_vowel_like = {
        let chars: Vec<char> = name.chars().rev().take(2).collect();
        chars.len() == 2
            && is_vowel(chars[1])
            && is_vowel(first_suffix_letter)
            && is_vowel(chars[0])
    };
    if last_two_vowel_like {
        name.pop();
    }
    if name.ends_with(first_suffix_letter) {
        name.pop();
    }
    name.push_str(suffix);
    name
}

/// Map titles gain `-ia`/`-land` most of the time (JS `addSuffix`).
fn decorate_map_name(name: String, rng: &mut StdRng) -> String {
    let mut name = name;
    let suffix = if chance(0.8, rng) { "ia" } else { "land" };
    if suffix == "ia" && name.chars().count() > 6 {
        name.truncate(3);
    } else if suffix == "land" && name.chars().count() > 6 {
        name.truncate(name.chars().count() - 5);
    }
    apply_suffix(name, suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn every_embedded_base_builds_a_working_chain() {
        let mut generator = NameGenerator::new();
        for base in NAME_BASES {
            for _ in 0..8 {
                let name = generator.get_base(
                    base.index as usize,
                    None,
                    None,
                    None,
                    &mut StdRng::seed_from_u64(u64::from(base.index) + 7),
                );
                assert_ne!(name, "ERROR", "base {} ({}) failed", base.index, base.name);
                assert!(
                    !name.trim().is_empty(),
                    "base {} produced whitespace",
                    base.index
                );
            }
        }
    }

    #[test]
    fn generated_names_respect_length_windows() {
        let mut generator = NameGenerator::new();
        let mut rng = StdRng::seed_from_u64(42);
        for base in NAME_BASES {
            for _ in 0..25 {
                let name = generator.get_base(base.index as usize, None, None, None, &mut rng);
                let length = name.chars().count() as u8;
                assert!(
                    (base.min_length..=base.max_length).contains(&length),
                    "base {} ({}) produced {name:?} outside {}-{}",
                    base.index,
                    base.name,
                    base.min_length,
                    base.max_length
                );
            }
        }
    }

    #[test]
    fn orthography_rules_hold_across_samples() {
        let mut generator = NameGenerator::new();
        let mut rng = StdRng::seed_from_u64(43);
        for _ in 0..200 {
            let name = generator.get_base(1, None, None, None, &mut rng); // English
            assert!(!name.ends_with(['\'', ' ', '-']));
            assert!(name.chars().next().is_some_and(|c| c.is_uppercase()));
            let letters = name.chars().collect::<Vec<_>>();
            for window in letters.windows(3) {
                assert!(
                    !(window[0] == window[1] && window[1] == window[2]),
                    "triple letter in {name}"
                );
            }
        }
    }

    #[test]
    fn same_seed_same_names() {
        let draw = |seed: u64| {
            let mut generator = NameGenerator::new();
            let mut rng = StdRng::seed_from_u64(seed);
            (0..10)
                .map(|_| generator.get_base(0, None, None, None, &mut rng))
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(99), draw(99));
        assert_ne!(draw(99), draw(100));
    }

    #[test]
    fn state_suffix_blends_without_awkward_repeats() {
        let mut generator = NameGenerator::new();
        let mut rng = StdRng::seed_from_u64(44);
        // German stems may gain -land/-ia; either way no doubled suffix.
        for _ in 0..50 {
            let stem = generator.get_base(0, Some(4), Some(6), None, &mut rng);
            let state = generator.get_state_name(&stem, 0, &mut rng);
            assert!(state.starts_with(stem.chars().next().unwrap().to_string().trim()));
            assert!(!state.ends_with("iaia"));
            assert!(!state.ends_with("landland"));
        }
        // Japanese always ends on a vowel or -u.
        for _ in 0..20 {
            let stem = generator.get_base(12, None, None, None, &mut rng);
            let state = generator.get_state_name(&stem, 12, &mut rng);
            let last = state.chars().next_back().unwrap();
            assert!(
                is_vowel(last.to_ascii_lowercase()) || last == 'u',
                "Japanese state {state} ends on {last}"
            );
        }
    }

    #[test]
    fn map_names_are_presentable() {
        let mut generator = NameGenerator::new();
        let mut rng = StdRng::seed_from_u64(45);
        for _ in 0..30 {
            let map_name = generator.get_map_name(&mut rng);
            assert!(!map_name.is_empty());
            assert!(
                map_name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_uppercase())
            );
        }
    }
}
