//! String helpers ported from `utils/stringUtils.js` and
//! `utils/languageUtils.js`.
//!
//! The JavaScript `parseTransform` helper and the `JSON.isValid` /
//! `JSON.safeParse` extensions are browser/serialization concerns and are
//! intentionally omitted here.

use rand::Rng;

use crate::utils::number_utils::round_to;

/// Characters treated as vowels by the JS language utilities
/// (`VOWELS` in `languageUtils.js`), transcribed verbatim.
pub const VOWELS: &str = "aeiouyɑ'əøɛœæɶɒɨɪɔɐʊɤɯаоиеёэыуюяàèìòùỳẁȁȅȉȍȕáéíóúýẃőűâêîôûŷŵäëïöüÿẅãẽĩõũỹąęįǫųāēīōūȳăĕĭŏŭǎěǐǒǔȧėȯẏẇạẹịọụỵẉḛḭṵṳ";

/// Whether the character counts as a vowel (JS `vowel(c)`).
#[must_use]
pub fn is_vowel(character: char) -> bool {
    VOWELS.contains(character)
}

/// Strip the last `count` characters, respecting char boundaries.
fn strip_last(text: &str, count: usize) -> String {
    let boundary = text
        .char_indices()
        .rev()
        .nth(count.saturating_sub(1))
        .map_or(0, |(index, _)| index);
    text[..boundary].to_string()
}

/// Last character of the text, if any.
fn last_char(text: &str) -> Option<char> {
    text.chars().next_back()
}

/// Remove vowels from the end of the string (JS `trimVowels`).
///
/// # Examples
///
/// ```
/// use fmg_core::utils::string_utils::trim_vowels;
///
/// assert_eq!(trim_vowels("Saxonya", 3), "Saxon");
/// assert_eq!(trim_vowels("Io", 3), "Io");
/// ```
#[must_use]
pub fn trim_vowels(text: &str, min_length: usize) -> String {
    let mut result = text.to_string();
    while result.chars().count() > min_length && last_char(&result).is_some_and(is_vowel) {
        result = strip_last(&result, 1);
    }
    result
}

/// Derive the adjective form of a noun (JS `getAdjective`).
///
/// Walks the 19-rule `adjectivizationRules` table from `languageUtils.js`
/// in order; each rule fires when its probability gate passes (`P(p)`) and
/// its suffix/shape condition matches. First match wins; the noun returns
/// unchanged when nothing applies.
#[allow(clippy::too_many_lines)]
pub fn get_adjective(noun: &str, rng: &mut rand::rngs::StdRng) -> String {
    let length = noun.chars().count();
    let is_ascii_word = !noun.is_empty() && noun.chars().all(|c| c.is_ascii_alphabetic());

    // 1. guo: " Guo$" (note leading space, e.g. "Xiang Guo")
    if rng.random::<f64>() < 1.0 && noun.ends_with(" Guo") {
        return strip_last(noun, 4);
    }
    // 2. orszag
    if noun.ends_with("orszag") {
        return if length < 9 {
            format!("{noun}ian")
        } else {
            strip_last(noun, 6)
        };
    }
    // 3. stan
    if noun.ends_with("stan") {
        return if length < 9 {
            format!("{noun}i")
        } else {
            trim_vowels(&strip_last(noun, 4), 3)
        };
    }
    // 4. land
    if noun.ends_with("land") {
        if length > 9 {
            return strip_last(noun, 4);
        }
        let root = trim_vowels(&strip_last(noun, 4), 0);
        return if root.chars().count() < 3 {
            format!("{noun}ic")
        } else if root.chars().count() < 4 {
            format!("{root}lish")
        } else {
            format!("{root}ish")
        };
    }
    // 5. que -> can
    if noun.ends_with("que") {
        return format!("{}can", strip_last(noun, 3));
    }
    // 6-11. bare vowel endings
    if noun.ends_with('a') {
        return format!("{noun}n");
    }
    if noun.ends_with('o') {
        return format!("{}an", strip_last(noun, 1));
    }
    if noun.ends_with('u') || noun.ends_with('i') || noun.ends_with('e') || noun.ends_with("ay") {
        return format!("{noun}an");
    }
    // 12. os
    if noun.ends_with("os") {
        let root = trim_vowels(&strip_last(noun, 2), 0);
        return if root.chars().count() < 4 {
            strip_last(noun, 1)
        } else {
            format!("{root}ian")
        };
    }
    // 13. es
    if noun.ends_with("es") {
        let root = trim_vowels(&strip_last(noun, 2), 0);
        return if root.chars().count() > 7 {
            strip_last(noun, 1)
        } else {
            format!("{root}ian")
        };
    }
    // 14-17. probabilistic -ese/-ian endings
    if noun.ends_with('l') && rng.random::<f64>() < 0.8 {
        return format!("{noun}ese");
    }
    if noun.ends_with('n') && rng.random::<f64>() < 0.8 {
        return format!("{noun}ese");
    }
    if noun.ends_with("ad") && rng.random::<f64>() < 0.8 {
        return format!("{noun}ian");
    }
    if noun.ends_with("an") && rng.random::<f64>() < 0.8 {
        return format!("{noun}ian");
    }
    // 18. ish: exactly six ASCII letters, p=0.25
    if is_ascii_word && length == 6 && rng.random::<f64>() < 0.25 {
        return format!("{}ish", trim_vowels(&strip_last(noun, 1), 3));
    }
    // 19. an: up to seven ASCII letters, p=0.5
    if is_ascii_word && length <= 7 && rng.random::<f64>() < 0.5 {
        return format!("{}an", trim_vowels(noun, 3));
    }

    noun.to_string()
}

/// Capitalize the first character of the text, leaving the rest untouched.
///
/// Port of the JavaScript `capitalize(string)`. Unlike the JavaScript
/// version this is Unicode-aware: it uppercases the first *grapheme*
/// boundary's first character rather than a raw UTF-16 code unit.
///
/// # Examples
///
/// ```
/// use fmg_core::utils::string_utils::capitalize_first;
///
/// assert_eq!(capitalize_first("hello world"), "Hello world");
/// ```
#[must_use]
pub fn capitalize_first(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
        None => String::new(),
    }
}

/// Split text into two halves at a word boundary, balancing lengths.
///
/// Port of the JavaScript `splitInTwo(str)`, used for wrapping long map
/// labels. The split point is chosen so both halves are as close to half
/// of the total length as possible without breaking words.
///
/// Single-word input yields the word in the first slot and an empty
/// second slot (the JavaScript version returned a one-element array).
///
/// # Examples
///
/// ```
/// use fmg_core::utils::string_utils::split_into_two_balanced;
///
/// // Halves may carry trailing spaces, mirroring the JavaScript
/// // original whose output is later joined with newline separators.
/// let [first_line, second_line] = split_into_two_balanced("Great Vale of Shadows");
/// assert_eq!(first_line, "Great Vale ");
/// assert_eq!(second_line, "of Shadows");
/// ```
#[must_use]
pub fn split_into_two_balanced(text: &str) -> [String; 2] {
    let half_length = text.len() / 2;
    let words: Vec<&str> = text.split(' ').collect();
    if words.len() < 2 {
        return [text.to_string(), String::new()];
    }

    let mut first = String::new();
    let mut middle = String::new();
    let mut last = String::new();
    let mut accumulated = String::new();

    for (index, word) in words.iter().enumerate() {
        let spaced = if index + 1 != words.len() {
            format!("{word} ")
        } else {
            (*word).to_string()
        };
        accumulated.push_str(&spaced);
        if first.is_empty() || accumulated.len() < half_length {
            first.push_str(&spaced);
        } else if middle.is_empty() {
            middle = spaced;
        } else {
            last.push_str(&spaced);
        }
    }

    if last.is_empty() {
        return [first, middle];
    }
    if first.len() < last.len() {
        [format!("{first}{middle}"), last]
    } else {
        [first, format!("{middle}{last}")]
    }
}

/// Round every numeric token embedded in the text to `decimal_places`.
///
/// Port of the JavaScript `round(s, d)`, which replaces numbers inside
/// generated SVG path data so files stay compact. A token starts with an
/// ASCII digit, `.`, or `-` and continues through digits, `.`, `e`, and
/// `-`; tokens that fail to parse as a number are emitted unchanged.
///
/// # Examples
///
/// ```
/// use fmg_core::utils::string_utils::round_numbers_in_text;
///
/// assert_eq!(
///     round_numbers_in_text("M10.12345 20.98765L30.1", 1),
///     "M10.1 21L30.1"
/// );
/// ```
#[must_use]
pub fn round_numbers_in_text(text: &str, decimal_places: u32) -> String {
    fn starts_token(character: char) -> bool {
        character.is_ascii_digit() || character == '.' || character == '-'
    }

    fn continues_token(character: char) -> bool {
        starts_token(character) || character == 'e'
    }

    fn flush_token(token: &mut String, output: &mut String, decimal_places: u32) {
        if token.is_empty() {
            return;
        }
        if let Ok(value) = token.parse::<f64>() {
            let rounded_value = round_to(value, decimal_places);
            // Emit integral results without a trailing ".0" to mirror how
            // JavaScript renders numbers in template strings.
            if rounded_value.fract() == 0.0 && rounded_value.abs() < 1e15 {
                output.push_str(&(rounded_value as i64).to_string());
            } else {
                output.push_str(&rounded_value.to_string());
            }
        } else {
            output.push_str(token);
        }
        token.clear();
    }

    let mut rounded_output = String::with_capacity(text.len());
    let mut current_token = String::new();
    for character in text.chars() {
        if (current_token.is_empty() && starts_token(character))
            || (!current_token.is_empty() && continues_token(character))
        {
            current_token.push(character);
        } else {
            flush_token(&mut current_token, &mut rounded_output, decimal_places);
            rounded_output.push(character);
        }
    }
    flush_token(&mut current_token, &mut rounded_output, decimal_places);
    rounded_output
}

/// Ordinal suffix per the JS `nth` formula — including its quirk of
/// rendering 1..9 as "nd"/"rd"/etc. when the modular index lands there
/// (kept for parity; callers use it only on large year values).
#[must_use]
pub fn ordinal(n: usize) -> String {
    const SUFFIXES: [&str; 3] = ["st", "nd", "rd"];
    let idx_i = (((n + 90) % 100) as isize - 10) % 10;
    let suffix = if idx_i >= 0 && (idx_i as usize) < SUFFIXES.len() {
        SUFFIXES[idx_i as usize]
    } else {
        "th"
    };
    format!("{n}{suffix}")
}

/// Two-letter code for a name, avoiding `restricted` codes (JS `abbreviate`).
#[must_use]
pub fn abbreviate(name: &str, restricted: &[&str]) -> String {
    let cleaned = name.replace("Old ", "O ").replace(['(', ')'], "");
    let words: Vec<&str> = cleaned.split(' ').filter(|w| !w.is_empty()).collect();
    let mut code = if words.len() == 2 {
        format!(
            "{}{}",
            words[0].chars().next().unwrap_or_default(),
            words[1].chars().next().unwrap_or_default()
        )
    } else {
        let letters: String = words.concat();
        letters.chars().take(2).collect()
    };
    let letters: String = words.concat();
    let mut i = 1;
    while i < letters.len().saturating_sub(1) && restricted.contains(&code.as_str()) {
        let c = letters.chars().nth(i).unwrap_or_default();
        code = format!(
            "{}{}",
            letters.chars().next().unwrap_or_default(),
            c.to_uppercase()
        );
        i += 1;
    }
    code
}

#[cfg(test)]
mod tests {
    #[test]
    fn ordinals_match_js_formula() {
        // JS nth quirk: suffix depends on the raw modular index.
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(113), "113th");
    }

    #[test]
    fn abbreviate_two_words_uses_initials() {
        assert_eq!(abbreviate("New York", &[]), "NY");
    }

    use super::*;
    use rand::SeedableRng;

    #[test]
    fn capitalize_first_handles_empty_and_unicode() {
        assert_eq!(capitalize_first(""), "");
        assert_eq!(capitalize_first("castle"), "Castle");
        assert_eq!(capitalize_first("aBc"), "ABc");
        assert_eq!(capitalize_first("\u{00e9}lan"), "\u{00c9}lan");
    }

    #[test]
    fn split_into_two_balances_word_boundaries() {
        let [first, second] = split_into_two_balanced("one two three four");
        assert!(!second.is_empty());
        let combined = format!("{first}{second}");
        assert_eq!(combined.trim_end(), "one two three four");

        let [single, empty] = split_into_two_balanced("solo");
        assert_eq!(single, "solo");
        assert_eq!(empty, "");
    }

    #[test]
    fn round_numbers_in_text_rounds_embedded_tokens() {
        assert_eq!(round_numbers_in_text("12.3456 -0.00001", 2), "12.35 0");
        assert_eq!(
            round_numbers_in_text("no numbers here", 1),
            "no numbers here"
        );
        assert_eq!(round_numbers_in_text("1e-3", 0), "0");
    }

    #[test]
    fn trim_vowels_stops_at_min_length() {
        assert_eq!(trim_vowels("Saxonya", 3), "Saxon");
        // Length guard fires before stripping once at/below minimum.
        assert_eq!(trim_vowels("Aaaae", 4), "Aaaa");
        assert_eq!(trim_vowels("Queens", 3), "Queens");
    }

    #[test]
    fn adjective_rules_match_js_actions() {
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        // Deterministic p=1 rules:
        assert_eq!(get_adjective("Xiang Guo", &mut rng), "Xiang");
        assert_eq!(get_adjective("Borszag", &mut rng), "Borszagian");
        // Short stan -> +"i"; long stan -> trimmed root.
        assert_eq!(get_adjective("Kurdstan", &mut rng), "Kurdstani");
        assert_eq!(get_adjective("Turkmenistan", &mut rng), "Turkmen");
        // Long land strips; short land builds -lish/-ish from the root.
        assert_eq!(get_adjective("Greenland", &mut rng), "Greenish");
        assert_eq!(get_adjective("Finland", &mut rng), "Finlish");
        assert_eq!(get_adjective("Slovakia", &mut rng), "Slovakian");
        assert_eq!(get_adjective("Congo", &mut rng), "Congan");
        assert_eq!(get_adjective("Togo", &mut rng), "Togan");
        // os/es roots:
        assert_eq!(get_adjective("Laos", &mut rng), "Lao");
    }
}
