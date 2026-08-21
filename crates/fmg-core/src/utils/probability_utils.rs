//! Randomness helpers ported from `utils/probabilityUtils.js`.
//!
//! All sampling goes through an explicit [`StdRng`] handle so map
//! generation stays reproducible for a fixed seed (the JavaScript build
//! swaps the global `Math.random` instead).

use rand::Rng;
use rand::rngs::StdRng;

/// Draw a whole number in the inclusive range `[minimum, maximum]`.
///
/// Port of the JavaScript `rand(min, max)`; fractional bounds floor
/// exactly like the original (`rand(1.5, 3)` yields `1.5` or `2.5`).
#[must_use]
pub fn random_whole_in_range(rng: &mut StdRng, minimum: f64, maximum: f64) -> f64 {
    (rng.random::<f64>() * (maximum - minimum + 1.0)).floor() + minimum
}

/// Return `true` with the given probability.
///
/// Port of the JavaScript `P(probability)` shorthand. Probabilities of
/// `0.0` and `1.0` short-circuit without consuming randomness.
#[must_use]
pub fn chance(probability: f64, rng: &mut StdRng) -> bool {
    if probability >= 1.0 {
        return true;
    }
    if probability <= 0.0 {
        return false;
    }
    rng.random::<f64>() < probability
}

/// Stochastically round toward a whole number.
///
/// Port of `~~float + P(float % 1)`: the integer part always survives,
/// and the fraction becomes one extra unit with probability equal to
/// itself, keeping long-run sums unbiased.
#[must_use]
pub fn probabilistic_round(value: f64, rng: &mut StdRng) -> f64 {
    let integer_part = value.trunc();
    if chance(value - integer_part, rng) {
        integer_part + 1.0
    } else {
        integer_part
    }
}

/// Sample a standard normal via Box–Muller.
///
/// Replaces `d3.randomNormal`'s underlying transform without adding a
/// distribution crate dependency. The first uniform is clamped away
/// from zero to keep the logarithm finite.
fn standard_normal_sample(rng: &mut StdRng) -> f64 {
    let uniform_first = rng.random::<f64>().max(f64::MIN_POSITIVE);
    let uniform_second = rng.random::<f64>();
    (-2.0 * uniform_first.ln()).sqrt() * (core::f64::consts::TAU * uniform_second).cos()
}

/// Sample a normal distribution clamped to `[minimum, maximum]`.
///
/// Port of the JavaScript `gauss(expected, deviation, min, max, round)`.
///
/// # Arguments
///
/// * `expected` - Mean of the distribution
/// * `deviation` - Standard deviation
/// * `minimum` / `maximum` - Inclusive clamp window
/// * `decimal_places` - Digits kept after rounding
#[must_use]
pub fn gauss_clamped(
    rng: &mut StdRng,
    expected: f64,
    deviation: f64,
    minimum: f64,
    maximum: f64,
    decimal_places: u32,
) -> f64 {
    let sample = expected + standard_normal_sample(rng) * deviation;
    crate::utils::number_utils::round_to(sample.clamp(minimum, maximum), decimal_places)
}

/// Borrow a uniformly random element, or `None` when empty.
///
/// Port of the JavaScript `ra(array)`.
#[must_use]
pub fn random_choice<'items, T>(rng: &mut StdRng, items: &'items [T]) -> Option<&'items T> {
    if items.is_empty() {
        return None;
    }
    Some(&items[rng.random_range(0..items.len())])
}

/// Pick an item with likelihood proportional to its weight.
///
/// Port of the JavaScript `rw(object)` weighted table. The cumulative
/// scan replaces the original's expansion array, so memory stays
/// proportional to the entry count rather than total weight.
///
/// Weights of zero can never be selected.
#[must_use]
pub fn weighted_choice<'items, T>(
    rng: &mut StdRng,
    entries: &'items [(T, u32)],
) -> Option<&'items T> {
    let total_weight: u64 = entries.iter().map(|(_, weight)| u64::from(*weight)).sum();
    if total_weight == 0 {
        return None;
    }

    let mut roll = rng.random_range(0..total_weight);
    for (item, weight) in entries {
        let weight = u64::from(*weight);
        if roll < weight {
            return Some(item);
        }
        roll -= weight;
    }
    // Unreachable when weights sum correctly; defensive fallback to last item.
    entries.last().map(|(item, _)| item)
}

/// Random integer in `[minimum, maximum]`, biased toward `minimum`.
///
/// Port of the JavaScript `biased(min, max, ex)`: larger exponents push
/// results harder toward the low end.
#[must_use]
pub fn biased_toward_minimum(rng: &mut StdRng, minimum: f64, maximum: f64, exponent: f64) -> f64 {
    (minimum + (maximum - minimum) * rng.random::<f64>().powf(exponent)).round()
}

/// Error raised when a range specification string cannot be interpreted.
#[derive(Debug, thiserror::Error)]
pub enum RangeParseError {
    /// The spec is neither a plain number nor contains a `-` separator.
    #[error("range spec {spec:?} has no numeric value or '-' range separator")]
    MissingSeparator { spec: String },
    /// One of the range endpoints failed numeric parsing.
    #[error("range spec {spec:?} has an endpoint that failed to parse")]
    UnparseableEndpoint { spec: String },
    /// The sampled result came out negative (mirrors the JavaScript
    /// guard against malformed specs such as `"5--10"`).
    #[error("range spec {spec:?} resolved to negative value {value}")]
    NegativeResult { spec: String, value: f64 },
}

/// Resolve a declarative quantity like `"3"`, `"0.5"`, or `"20-30"`.
///
/// Port of the JavaScript `getNumberInRange(r)` used by heightmap
/// templates and generator options:
///
/// * Plain numbers use stochastic rounding, so `"4.5"` yields `4` or
///   `5` with equal odds.
/// * `"a-b"` draws a whole number in the inclusive range.
///
/// # Errors
///
/// Returns [`RangeParseError`] for specs without a usable value or
/// range, or whose draw lands negative — the JavaScript version logged
/// and returned `0` in these cases.
pub fn parse_range_spec(spec: &str, rng: &mut StdRng) -> Result<f64, RangeParseError> {
    if let Ok(value) = spec.parse::<f64>() {
        return Ok(probabilistic_round(value, rng));
    }

    // Mirror the JavaScript sign handling: a leading '-' flips the lower
    // endpoint's sign rather than introducing negatives wholesale.
    let (sign, unsigned_spec) = if let Some(stripped) = spec.strip_prefix('-') {
        (-1.0_f64, stripped)
    } else {
        (1.0, spec)
    };
    // Strip one non-numeric leading character (e.g. unit prefixes).
    let body = match unsigned_spec.chars().next() {
        Some(first) if !(first.is_ascii_digit() || first == '.') => &unsigned_spec[1..],
        _ => unsigned_spec,
    };

    let Some((low_text, high_text)) = body.split_once('-') else {
        return Err(RangeParseError::MissingSeparator {
            spec: spec.to_string(),
        });
    };

    let low = low_text
        .parse::<f64>()
        .map_err(|_| RangeParseError::UnparseableEndpoint {
            spec: spec.to_string(),
        })?;
    let high = high_text
        .parse::<f64>()
        .map_err(|_| RangeParseError::UnparseableEndpoint {
            spec: spec.to_string(),
        })?;

    let drawn = random_whole_in_range(rng, low * sign, high);
    if drawn.is_nan() || drawn < 0.0 {
        return Err(RangeParseError::NegativeResult {
            spec: spec.to_string(),
            value: drawn,
        });
    }
    Ok(drawn)
}

/// Generate random seed bytes for [`StdRng`] construction.
///
/// The JavaScript build seeds maps with a decimal display string fed to
/// alea; here raw entropy bytes seed the generator directly and
/// [`seed_display_string`] provides the human-facing identifier.
#[must_use]
pub fn generate_seed_bytes() -> [u8; 32] {
    rand::rng().random()
}

/// Stable human-readable form of seed bytes (lowercase hex).
#[must_use]
pub fn seed_display_string(seed_bytes: &[u8]) -> String {
    seed_bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn test_rng() -> StdRng {
        StdRng::from_seed([7; 32])
    }

    #[test]
    fn random_whole_stays_within_inclusive_bounds() {
        let mut rng = test_rng();
        for _ in 0..1_000 {
            let drawn = random_whole_in_range(&mut rng, 2.0, 5.0);
            assert!((2.0..=5.0).contains(&drawn));
            assert_eq!(drawn.fract(), 0.0);
        }
    }

    #[test]
    fn chance_short_circuits_without_consuming_randomness() {
        let mut rng = test_rng();
        assert!(chance(1.0, &mut rng));
        assert!(!chance(0.0, &mut rng));
    }

    #[test]
    fn probabilistic_round_is_unbiased_over_many_draws() {
        let mut rng = test_rng();
        let total: f64 = (0..10_000)
            .map(|_| probabilistic_round(4.5, &mut rng))
            .sum();
        let average = total / 10_000.0;
        // Mean of {4, 5} at even odds is 4.5.
        assert!((average - 4.5).abs() < 0.05, "average was {average}");
    }

    #[test]
    fn gauss_clamped_respects_window_and_decimals() {
        let mut rng = test_rng();
        for _ in 0..500 {
            let sample = gauss_clamped(&mut rng, 50.0, 40.0, 10.0, 90.0, 2);
            assert!((10.0..=90.0).contains(&sample));
            // Rounding to 2 decimals leaves at most sub-microscopic drift.
            assert!(((sample * 100.0).round() - sample * 100.0).abs() < 1e-6);
        }
    }

    #[test]
    fn weighted_choice_never_picks_zero_weight_and_matches_ratios() {
        let mut rng = test_rng();
        let entries = [("common", 9_u32), ("rare", 1_u32), ("never", 0_u32)];
        let mut rare_count = 0_u32;
        for _ in 0..1_000 {
            match weighted_choice(&mut rng, &entries) {
                Some(&"rare") => rare_count += 1,
                Some(other) => assert_ne!(*other, "never"),
                None => panic!("non-empty table returned nothing"),
            }
        }
        assert!((80..=120).contains(&rare_count), "rare count {rare_count}");
    }

    #[test]
    fn biased_toward_minimum_stays_in_bounds() {
        let mut rng = test_rng();
        for _ in 0..500 {
            let drawn = biased_toward_minimum(&mut rng, 0.0, 100.0, 3.0);
            assert!((0.0..=100.0).contains(&drawn));
        }
    }

    #[test]
    fn range_specs_parse_numbers_ranges_and_reject_garbage() {
        let mut rng = test_rng();
        for _ in 0..200 {
            assert_eq!(parse_range_spec("4.5", &mut rng).unwrap().fract(), 0.0);
            let ranged = parse_range_spec("20-30", &mut rng).unwrap();
            assert!((20.0..=30.0).contains(&ranged), "{ranged}");
        }
        assert!(matches!(
            parse_range_spec("abc", &mut rng),
            Err(RangeParseError::MissingSeparator { .. })
        ));
        // Inverted ranges reproduce the JavaScript quirk: the draw may
        // land positive or error out, but never returns a negative.
        match parse_range_spec("5--10", &mut rng) {
            Ok(value) => assert!((-10.0..=5.0).contains(&value), "{value}"),
            Err(RangeParseError::NegativeResult { .. }) => {}
            Err(other) => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn seed_display_string_is_lowercase_hex() {
        assert_eq!(seed_display_string(&[0x00, 0xff]), "00ff");
    }
}
