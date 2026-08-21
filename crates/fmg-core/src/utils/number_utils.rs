//! Numeric helpers ported from `utils/numberUtils.js`.
//!
//! The JavaScript `minmax(value, min, max)` and `lim(value)` helpers map
//! directly onto [`f64::clamp`] in Rust, so they are intentionally not
//! reimplemented here; use `value.clamp(min, max)` at call sites instead.

/// Round a value to a fixed number of decimal places.
///
/// Port of the JavaScript `rn(v, d)` helper used pervasively by the
/// generator for stable output formatting.
///
/// # Arguments
///
/// * `value` - The value to round
/// * `decimal_places` - Number of decimal places to keep
///
/// # Examples
///
/// ```
/// use fmg_core::utils::number_utils::round_to;
///
/// assert_eq!(round_to(1.23456, 2), 1.23);
/// assert_eq!(round_to(9.5, 0), 10.0);
/// ```
#[must_use]
pub fn round_to(value: f64, decimal_places: u32) -> f64 {
    let scale = 10_f64.powi(i32::try_from(decimal_places).unwrap_or(i32::MAX));
    (value * scale).round() / scale
}

/// Normalize a value into the unit interval `[0.0, 1.0]`.
///
/// Values below `minimum` clamp to `0.0`; values above `maximum` clamp
/// to `1.0`, mirroring the JavaScript `normalize(val, min, max)`.
///
/// # Arguments
///
/// * `value` - The raw measurement
/// * `minimum` - Lower bound of the source range
/// * `maximum` - Upper bound of the source range
///
/// # Panics
///
/// Panics only through the floating-point division if `minimum ==
/// maximum`, which callers must treat as a configuration error.
#[must_use]
pub fn normalized(value: f64, minimum: f64, maximum: f64) -> f64 {
    ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
}

/// Linearly interpolate between two values.
///
/// Port of the JavaScript `lerp(a, b, t)`. An `amount` of `0.0` yields
/// `from` and `1.0` yields `to`; values outside `[0.0, 1.0]` extrapolate.
#[must_use]
pub fn interpolate(from: f64, to: f64, amount: f64) -> f64 {
    from + (to - from) * amount
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_to_matches_decimal_expectations() {
        assert_eq!(round_to(7.654_32, 2), 7.65);
        assert_eq!(round_to(-1.005, 2), -1.0);
        assert_eq!(round_to(12.345, 0), 12.0);
        assert_eq!(round_to(0.000_001, 6), 0.000_001);
    }

    #[test]
    fn normalized_clamps_outliers_into_unit_interval() {
        assert_eq!(normalized(5.0, 0.0, 10.0), 0.5);
        assert_eq!(normalized(-7.0, 0.0, 10.0), 0.0);
        assert_eq!(normalized(42.0, 0.0, 10.0), 1.0);
    }

    #[test]
    fn interpolate_hits_endpoints_and_midpoint() {
        assert_eq!(interpolate(0.0, 10.0, 0.0), 0.0);
        assert_eq!(interpolate(0.0, 10.0, 1.0), 10.0);
        assert!((interpolate(0.0, 10.0, 0.25) - 2.5).abs() < 1e-12);
    }
}
