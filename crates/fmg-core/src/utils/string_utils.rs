//! String helpers ported from `utils/stringUtils.js`.
//!
//! The JavaScript `parseTransform` helper and the `JSON.isValid` /
//! `JSON.safeParse` extensions are browser/serialization concerns and are
//! intentionally omitted here.

use crate::utils::number_utils::round_to;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
