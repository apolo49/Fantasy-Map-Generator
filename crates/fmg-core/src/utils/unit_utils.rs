//! Unit conversion and formatting helpers ported from `utils/unitUtils.js`.

use crate::utils::number_utils::round_to;

/// Temperature scales supported by map options.
///
/// Replaces the JavaScript `temperatureConversionMap` keyed by display
/// symbols; the enum gives exhaustiveness checking at compile time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TemperatureScale {
    /// Degrees Celsius (map generation works in Celsius internally).
    #[default]
    Celsius,
    /// Degrees Fahrenheit.
    Fahrenheit,
    /// Kelvin.
    Kelvin,
    /// Degrees Rankine.
    Rankine,
    /// Degrees Delisle.
    Delisle,
    /// Degrees Newton.
    Newton,
    /// Degrees Réaumur.
    Reaumur,
    /// Degrees Rømer.
    Romer,
}

impl TemperatureScale {
    /// Resolve a scale from its display symbol (`"°C"`, `"K"`, `"°Ré"`...).
    ///
    /// Returns `None` for unknown symbols so callers can fall back to the
    /// default scale explicitly.
    #[must_use]
    pub fn from_symbol(symbol: &str) -> Option<Self> {
        match symbol {
            "°C" => Some(Self::Celsius),
            "°F" => Some(Self::Fahrenheit),
            "K" => Some(Self::Kelvin),
            "°R" => Some(Self::Rankine),
            "°De" => Some(Self::Delisle),
            "°N" => Some(Self::Newton),
            "°Ré" => Some(Self::Reaumur),
            "°Rø" => Some(Self::Romer),
            _ => None,
        }
    }

    /// The symbol shown next to formatted temperatures.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
            Self::Kelvin => "K",
            Self::Rankine => "°R",
            Self::Delisle => "°De",
            Self::Newton => "°N",
            Self::Reaumur => "°Ré",
            Self::Romer => "°Rø",
        }
    }

    /// Convert a Celsius temperature into a display string on this scale.
    ///
    /// # Arguments
    ///
    /// * `temp_celsius` - Temperature in degrees Celsius
    ///
    /// # Examples
    ///
    /// ```
    /// use fmg_core::utils::unit_utils::TemperatureScale;
    ///
    /// assert_eq!(TemperatureScale::Celsius.format_from_celsius(-5.4), "-5°C");
    /// assert_eq!(TemperatureScale::Fahrenheit.format_from_celsius(0.0), "32°F");
    /// ```
    #[must_use]
    pub fn format_from_celsius(self, temp_celsius: f64) -> String {
        let converted = match self {
            Self::Celsius => temp_celsius,
            Self::Fahrenheit => (temp_celsius * 9.0) / 5.0 + 32.0,
            Self::Kelvin => temp_celsius + 273.15,
            Self::Rankine => ((temp_celsius + 273.15) * 9.0) / 5.0,
            Self::Delisle => ((100.0 - temp_celsius) * 3.0) / 2.0,
            Self::Newton => (temp_celsius * 33.0) / 100.0,
            Self::Reaumur => (temp_celsius * 4.0) / 5.0,
            Self::Romer => (temp_celsius * 21.0) / 40.0 + 7.5,
        };
        format!("{}{}", round_to(converted, 0), self.symbol())
    }
}

/// Format a quantity compactly with an SI-style magnitude suffix.
///
/// Port of the JavaScript `si(n)` used for population counters
/// (`1234567` renders as `"1.2M"`). Thresholds mirror the original so
/// UI text stays familiar.
///
/// # Examples
///
/// ```
/// use fmg_core::utils::unit_utils::format_si_count;
///
/// assert_eq!(format_si_count(12_345_678.0), "12.3M");
/// assert_eq!(format_si_count(4_200.0), "4.2K");
/// assert_eq!(format_si_count(250_000_000.0), "250M");
/// ```
#[must_use]
pub fn format_si_count(value: f64) -> String {
    if value >= 1e9 {
        format!("{}B", round_to(value / 1e9, 1))
    } else if value >= 1e8 {
        format!("{}M", round_to(value / 1e6, 0))
    } else if value >= 1e6 {
        format!("{}M", round_to(value / 1e6, 1))
    } else if value >= 1e4 {
        format!("{}K", round_to(value / 1e3, 0))
    } else if value >= 1e3 {
        format!("{}K", round_to(value / 1e3, 1))
    } else {
        format!("{}", round_to(value, 0))
    }
}

/// Error produced when parsing user-entered metric quantities.
#[derive(Debug, thiserror::Error)]
pub enum MetricCountError {
    /// No digits were found in the input.
    #[error("metric count {0:?} contains no digits")]
    NoDigits(String),
    /// The numeric part could not be parsed.
    #[error("numeric part of {0:?} failed to parse")]
    InvalidNumber(String),
}

/// Parse a user-entered quantity with an optional K/M/B metric suffix.
///
/// Port of the JavaScript `getInteger(value)`: `"12K"` becomes `12000`.
/// Fractional inputs truncate toward zero like JavaScript `parseInt`.
///
/// # Errors
///
/// Returns [`MetricCountError`] when the text has no parsable digits.
///
/// # Examples
///
/// ```
/// use fmg_core::utils::unit_utils::parse_metric_count;
///
/// assert_eq!(parse_metric_count("12K").unwrap(), 12_000);
/// assert_eq!(parse_metric_count("2.5M").unwrap(), 2_500_000);
/// ```
pub fn parse_metric_count(text: &str) -> Result<i64, MetricCountError> {
    let trimmed = text.trim();
    let (multiplier, digits) = match trimmed.chars().last() {
        Some('K') | Some('k') => (1_000_i64, &trimmed[..trimmed.len() - 1]),
        Some('M') | Some('m') => (1_000_000, &trimmed[..trimmed.len() - 1]),
        Some('B') | Some('b') => (1_000_000_000, &trimmed[..trimmed.len() - 1]),
        _ => (1, trimmed),
    };

    let numeric_part: String = digits
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if numeric_part.is_empty() {
        return Err(MetricCountError::NoDigits(text.to_string()));
    }
    let parsed = numeric_part
        .parse::<f64>()
        .map_err(|_| MetricCountError::InvalidNumber(text.to_string()))?;
    Ok((parsed * multiplier as f64) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_formats_match_javascript_conversions() {
        assert_eq!(TemperatureScale::Celsius.format_from_celsius(-5.4), "-5°C");
        assert_eq!(
            TemperatureScale::Fahrenheit.format_from_celsius(0.0),
            "32°F"
        );
        assert_eq!(TemperatureScale::Kelvin.format_from_celsius(0.0), "273K"); // rn drops .15
        assert_eq!(TemperatureScale::Delisle.format_from_celsius(100.0), "0°De");
        assert_eq!(TemperatureScale::Romer.format_from_celsius(0.0), "8°Rø"); // JS half-up rounding
    }

    #[test]
    fn every_symbol_round_trips_through_from_symbol() {
        for symbol in ["°C", "°F", "K", "°R", "°De", "°N", "°Ré", "°Rø"] {
            assert!(TemperatureScale::from_symbol(symbol).is_some(), "{symbol}");
        }
        assert_eq!(TemperatureScale::from_symbol("celsius"), None);
    }

    #[test]
    fn si_formatting_hits_each_magnitude_bracket() {
        assert_eq!(format_si_count(999.0), "999");
        assert_eq!(format_si_count(1_500.0), "1.5K");
        assert_eq!(format_si_count(50_000.0), "50K");
        assert_eq!(format_si_count(1_234_567.0), "1.2M");
        assert_eq!(format_si_count(250_000_000.0), "250M");
        assert_eq!(format_si_count(2_000_000_000.0), "2B");
    }

    #[test]
    fn metric_counts_parse_suffixes_and_reject_garbage() {
        assert_eq!(parse_metric_count("12K").unwrap(), 12_000);
        assert_eq!(parse_metric_count("2.5M").unwrap(), 2_500_000);
        assert_eq!(parse_metric_count("3B").unwrap(), 3_000_000_000);
        assert_eq!(parse_metric_count("750").unwrap(), 750);
        assert!(parse_metric_count("K").is_err());
        assert!(parse_metric_count("").is_err());
    }
}
