//! Climate classification: Holdridge life zones, Köppen codes, ecotone margins.
//!
//! Roles per the Phase-1 plan:
//! * **Holdridge** is the primary zone system Milestone B biomes build on.
//! * **Köppen codes** label cells and act as an independent oracle.
//! * **Ecotone margins** flag transition cells where two zones nearly
//!   tie, enabling blended biomes later.
//!
//! References: Holdridge (1967) life-zone chart; Peel, Finlayson &
//! McMahon (2007) updated Köppen-Geiger classification.

use crate::climate::{Climate, ClimateField};

/// Mean of monthly temperatures, negative months clamped to zero and
/// everything capped at 30 degrees — Holdridge's biotemperature.
#[must_use]
pub fn biotemperature(climate: &ClimateField, cell_index: usize) -> f64 {
    let month_count = climate.month_count();
    let mut total = 0.0;
    for month_index in 0..month_count {
        let t = f64::from(climate.get(cell_index, month_index));
        total += t.clamp(0.0, 30.0);
    }
    total / month_count.max(1) as f64
}

/// Annual precipitation total in millimetres.
#[must_use]
pub fn annual_precipitation(climate: &ClimateField, cell_index: usize) -> f64 {
    let month_count = climate.month_count();
    let mut total = 0.0;
    for month_index in 0..month_count {
        total += f64::from(climate.get(cell_index, month_index));
    }
    total
}

/// Holdridge potential evapotranspiration, mm/year.
///
/// The original formulation sums the monthly mean temperatures
/// (freezing months contribute nothing, mirroring the biotemperature
/// clamp) and scales by 1.65 mm per degree-month.
#[must_use]
pub fn potential_evapotranspiration_mm(climate: &Climate, cell_index: usize) -> f64 {
    let month_count = climate.temperature.month_count();
    let mut total = 0.0;
    for month_index in 0..month_count {
        let t = f64::from(climate.temperature.get(cell_index, month_index));
        total += t.clamp(0.0, 30.0);
    }
    1.65 * total
}

/// Holdridge latitudinal regions by biotemperature band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LatitudinalRegion {
    /// Below 1.5 degrees biotemperature.
    Polar,
    /// 1.5 to 3 degrees.
    Alpine,
    /// 3 to 6 degrees.
    Boreal,
    /// 6 to 12 degrees.
    CoolTemperate,
    /// 12 to 24 degrees.
    WarmTemperate,
    /// 24 degrees and above.
    Tropical,
}

impl LatitudinalRegion {
    /// Classify from biotemperature.
    #[must_use]
    pub fn from_biotemperature(biotemperature_celsius: f64) -> Self {
        match biotemperature_celsius {
            b if b < 1.5 => Self::Polar,
            b if b < 3.0 => Self::Alpine,
            b if b < 6.0 => Self::Boreal,
            b if b < 12.0 => Self::CoolTemperate,
            b if b < 24.0 => Self::WarmTemperate,
            _ => Self::Tropical,
        }
    }

    /// Ordinal position on the temperature axis (0 = coldest).
    #[must_use]
    pub fn ordinal(self) -> usize {
        match self {
            Self::Polar => 0,
            Self::Alpine => 1,
            Self::Boreal => 2,
            Self::CoolTemperate => 3,
            Self::WarmTemperate => 4,
            Self::Tropical => 5,
        }
    }

    /// Region from an ordinal, clamped to the valid range.
    #[must_use]
    pub fn from_ordinal(ordinal: f64) -> Self {
        let clamped = ordinal.clamp(0.0, 5.0);
        let band_top = 1.5 * 2_f64.powf(clamped + 1.0);
        Self::from_biotemperature(band_top - 0.001)
    }
}

/// Holdridge humidity provinces by potential-evapotranspiration ratio,
/// each boundary doubling per the original hexagonal chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HumidityProvince {
    /// PER below 0.125.
    Perhumid,
    /// PER 0.125 to 0.25.
    Humid,
    /// PER 0.25 to 0.5.
    Moist,
    /// PER 0.5 to 1.0.
    Dry,
    /// PER 1.0 to 2.0.
    Semiarid,
    /// PER 2.0 to 4.0.
    Arid,
    /// PER 4.0 and above.
    Perarid,
}

impl HumidityProvince {
    /// Classify from the potential-evapotranspiration ratio.
    #[must_use]
    pub fn from_ratio(ratio: f64) -> Self {
        match ratio {
            r if r < 0.125 => Self::Perhumid,
            r if r < 0.25 => Self::Humid,
            r if r < 0.5 => Self::Moist,
            r if r < 1.0 => Self::Dry,
            r if r < 2.0 => Self::Semiarid,
            r if r < 4.0 => Self::Arid,
            _ => Self::Perarid,
        }
    }

    /// Ordinal position on the humidity axis (0 = wettest).
    #[must_use]
    pub fn ordinal(self) -> usize {
        match self {
            Self::Perhumid => 0,
            Self::Humid => 1,
            Self::Moist => 2,
            Self::Dry => 3,
            Self::Semiarid => 4,
            Self::Arid => 5,
            Self::Perarid => 6,
        }
    }

    /// Province from an ordinal fraction, clamped to the valid range.
    #[must_use]
    pub fn from_ordinal(ordinal: f64) -> Self {
        let clamped = ordinal.clamp(0.0, 6.0);
        Self::from_ratio(0.125 * 2_f64.powf(clamped))
    }
}

/// A Holdridge life zone: region crossed with humidity province.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldridgeZone {
    /// Temperature-side region.
    pub region: LatitudinalRegion,
    /// Wetness-side province.
    pub province: HumidityProvince,
}

/// Classify one cell's Holdridge zone.
///
/// Returns the zone plus the biotemperature and evapotranspiration
/// ratio that produced it, for downstream tuning and debugging.
#[must_use]
pub fn holdridge_zone(climate: &Climate, cell_index: usize) -> (HoldridgeZone, f64, f64) {
    let biotemp = biotemperature(&climate.temperature, cell_index);
    let precipitation = annual_precipitation(&climate.precipitation_mm, cell_index);
    let pet = potential_evapotranspiration_mm(climate, cell_index);
    let ratio = if precipitation > 0.0 {
        pet / precipitation
    } else {
        f64::INFINITY
    };
    let zone = HoldridgeZone {
        region: LatitudinalRegion::from_biotemperature(biotemp),
        province: HumidityProvince::from_ratio(ratio),
    };
    (zone, biotemp, ratio)
}

/// Köppen main groups, in evaluation-priority order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KoppenGroup {
    /// Tropical (coldest month at or above 18).
    Tropical,
    /// Arid (annual precipitation below the temperature-scaled threshold).
    Arid,
    /// Warm temperate (coldest month above -3, below 18).
    Temperate,
    /// Continental (coldest month at or below -3, warmest at or above 10).
    Continental,
    /// Polar (warmest month below 10).
    Polar,
}

/// Full Köppen-Geiger code (group letter plus subtype letters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoppenCode {
    /// Main group letter: A, B, C, D, or E.
    pub group: char,
    /// Subtype letters following the group.
    pub subtypes: String,
}

impl KoppenCode {
    /// Compact rendering such as "Csb".
    #[must_use]
    pub fn as_code(&self) -> String {
        format!("{}{}", self.group, self.subtypes)
    }
}

fn driest_month(monthly_precipitation: &[f64]) -> (usize, f64) {
    let mut best = 0;
    let mut best_value = f64::INFINITY;
    for (index, &value) in monthly_precipitation.iter().enumerate() {
        if value < best_value {
            best_value = value;
            best = index;
        }
    }
    (best, best_value)
}

fn wettest_month(monthly_precipitation: &[f64]) -> f64 {
    monthly_precipitation
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Classify a cell's Köppen-Geiger code.
///
/// Reads surface temperature and precipitation for the cell from the
/// climate bundle and applies the standard Peel et al. decision tree.
#[must_use]
pub fn koppen_code(climate: &Climate, cell_index: usize) -> KoppenCode {
    let month_count = climate.temperature.month_count();
    let mut temperatures = Vec::with_capacity(month_count);
    let mut precipitation = Vec::with_capacity(month_count);
    for month_index in 0..month_count {
        temperatures.push(f64::from(climate.temperature.get(cell_index, month_index)));
        precipitation.push(f64::from(
            climate.precipitation_mm.get(cell_index, month_index),
        ));
    }

    let mean_temperature = temperatures.iter().sum::<f64>() / month_count as f64;
    let annual_precipitation_total: f64 = precipitation.iter().sum();
    let warmest = temperatures
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let coldest = temperatures.iter().copied().fold(f64::INFINITY, f64::min);

    // Split the year into a warmer and cooler half for seasonal shares.
    let mut sorted_by_temperature = temperatures.clone();
    sorted_by_temperature.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    let half = (month_count / 2).max(1);
    let warmer_half: Vec<f64> = sorted_by_temperature[..half].to_vec();
    let summer_precipitation: f64 = precipitation
        .iter()
        .zip(&temperatures)
        .filter(|(_, t)| warmer_half.contains(t))
        .map(|(p, _)| *p)
        .sum();
    let winter_share = 1.0 - summer_precipitation / annual_precipitation_total.max(1.0);

    // E: polar.
    if warmest < 10.0 {
        let kind = if coldest < 0.0 { "F" } else { "T" };
        return KoppenCode {
            group: 'E',
            subtypes: kind.to_string(),
        };
    }

    // B: arid via the standard threshold family.
    let arid_threshold = if winter_share >= 0.7 {
        2.0 * mean_temperature + 28.0
    } else if winter_share >= 0.3 {
        2.0 * mean_temperature + 14.0
    } else {
        2.0 * mean_temperature
    };
    if annual_precipitation_total < arid_threshold {
        let heat = if mean_temperature >= 18.0 { 'h' } else { 'k' };
        if annual_precipitation_total < arid_threshold * 0.5 {
            return KoppenCode {
                group: 'B',
                subtypes: format!("W{heat}"),
            };
        }
        return KoppenCode {
            group: 'B',
            subtypes: format!("S{heat}"),
        };
    }

    // A: tropical.
    if coldest >= 18.0 {
        let (_, driest_value) = driest_month(&precipitation);
        let subtype = if driest_value >= 60.0 {
            "f"
        } else if driest_value >= 100.0 - annual_precipitation_total / 25.0 {
            "m"
        } else {
            "w"
        };
        return KoppenCode {
            group: 'A',
            subtypes: subtype.to_string(),
        };
    }

    // C vs D by coldest-month floor.
    let group = if coldest > -3.0 { 'C' } else { 'D' };

    // Second letter: summer-dry s, winter-dry w, otherwise f.
    let (_, driest_value) = driest_month(&precipitation);
    let wettest_value = wettest_month(&precipitation);
    let second = if summer_precipitation < annual_precipitation_total * 0.33 && driest_value < 40.0
    {
        "s"
    } else if winter_share >= 0.7
        || (driest_value < wettest_value / 3.0
            && summer_precipitation < annual_precipitation_total / 3.0)
    {
        "w"
    } else {
        "f"
    };

    // Third letter: a (hot), b (warm), c (cool) by heat of the summer.
    let months_above_10 = temperatures.iter().filter(|&&t| t > 10.0).count();
    let third = if warmest >= 22.0 {
        "a"
    } else if months_above_10 >= 4 {
        "b"
    } else {
        "c"
    };

    KoppenCode {
        group,
        subtypes: format!("{second}{third}"),
    }
}

/// Distance from `value` to the nearest boundary in a doubling ladder,
/// normalised so zero sits on a boundary and one at the interval centre.
fn boundary_proximity(value: f64, bounds: &[f64]) -> f64 {
    if value < bounds[0] || value >= bounds[bounds.len() - 1] {
        return 1.0;
    }
    for window in bounds.windows(2) {
        if window.contains(&value) {
            let fraction = (value - window[0]) / (window[1] - window[0]);
            return fraction.min(1.0 - fraction) * 2.0;
        }
    }
    1.0
}

/// Distance of a cell's climate position to the nearest zone boundary,
/// normalised so values near zero mark genuine transition belts.
///
/// Computed on both Holdridge axes: biotemperature region bounds
/// (1.5/3/6/12/24 degrees) and PER province bounds (doublings from
/// 0.125 to 8.0).
#[must_use]
pub fn ecotone_margin(biotemperature_celsius: f64, per_ratio: f64) -> f64 {
    const BIOTEMPERATURE_BOUNDS: [f64; 6] = [1.5, 3.0, 6.0, 12.0, 24.0, 48.0];
    const RATIO_BOUNDS: [f64; 8] = [0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

    let temperature_axis = boundary_proximity(biotemperature_celsius, &BIOTEMPERATURE_BOUNDS);
    let humidity_axis = if per_ratio.is_finite() {
        boundary_proximity(per_ratio, &RATIO_BOUNDS)
    } else {
        1.0 // infinitely dry sits deep inside Perarid
    };
    temperature_axis.min(humidity_axis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::climate::{Climate, ClimateField};

    /// Build a climate bundle holding one cell's monthly series.
    fn single_cell_field(temperatures: &[f32], precipitation: &[f32]) -> Climate {
        let month_count = temperatures.len();
        let mut temperature = ClimateField::filled(2, month_count, 0.0);
        let mut precipitation_mm = ClimateField::filled(2, month_count, 0.0);
        for (month, value) in temperatures.iter().enumerate() {
            temperature.set(0, month, *value);
            temperature.set(1, month, *value);
        }
        for (month, value) in precipitation.iter().enumerate() {
            precipitation_mm.set(0, month, *value);
            precipitation_mm.set(1, month, *value);
        }
        Climate {
            temperature,
            precipitation_mm,
            ..Climate::default()
        }
    }

    #[test]
    fn amazon_like_climate_is_tropical_and_humid() {
        let temps = [27.0_f32; 12];
        let rain = [210.0_f32; 12];
        let field = single_cell_field(&temps, &rain);
        let (zone, bt, ratio) = holdridge_zone(&field, 0);
        assert_eq!(zone.region, LatitudinalRegion::Tropical);
        assert_eq!(zone.province, HumidityProvince::Humid);
        assert!(bt > 26.0 && bt <= 30.0);
        // PET ~ 1.65 * 324 = 535 mm against 2520 mm of rain.
        assert!((ratio - 0.21).abs() < 0.02, "ratio {ratio}");
    }

    #[test]
    fn desert_marginal_climate_lands_in_perarid_warm_temperate() {
        let temps = [22.0_f32; 12];
        let rain = [7.0_f32; 12];
        let field = single_cell_field(&temps, &rain);
        let (zone, _, ratio) = holdridge_zone(&field, 0);
        assert_eq!(zone.region, LatitudinalRegion::WarmTemperate);
        assert_eq!(zone.province, HumidityProvince::Perarid);
        // Corrected Holdridge PET puts true deserts around PER 4-6.
        assert!(ratio > 4.0, "ratio {ratio}");
    }

    #[test]
    fn taiga_climate_is_boreal_with_reasonable_wetness() {
        // Genuinely boreal: short cool summer, long freezing winter.
        let temps = [
            -15.0, -13.0, -6.0, 3.0, 10.0, 14.0, 16.0, 13.5, 7.0, 2.0, -6.0, -12.0,
        ];
        let rain = [
            40.0, 35.0, 40.0, 45.0, 55.0, 75.0, 85.0, 80.0, 65.0, 55.0, 50.0, 45.0,
        ];
        let field = single_cell_field(&temps, &rain);
        let (zone, bt, _) = holdridge_zone(&field, 0);
        assert_eq!(zone.region, LatitudinalRegion::Boreal);
        assert!(
            matches!(
                zone.province,
                HumidityProvince::Moist | HumidityProvince::Humid | HumidityProvince::Dry
            ),
            "unexpected province {:?}",
            zone.province
        );
        // Biotemperature ignores freezing months entirely.
        assert!(bt < 6.0 && bt > 3.0, "bt {bt}");
    }

    #[test]
    fn koppen_codes_match_reference_climates() {
        // Singapore: Af - every month wet and hot.
        let temps = [27.5_f32; 12];
        let rain = [200.0_f32; 12];
        let field = single_cell_field(&temps, &rain);
        assert_eq!(koppen_code(&field, 0).as_code(), "Af");

        // Cairo-like: hot desert with trace winter rain -> BWh.
        let cairo_temps = [
            13.0, 14.5, 17.5, 21.5, 25.5, 28.5, 29.5, 29.0, 27.0, 23.5, 18.0, 14.5,
        ];
        let cairo_rain = [5.0, 4.0, 3.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 6.0];
        let cairo = single_cell_field(&cairo_temps, &cairo_rain);
        assert_eq!(koppen_code(&cairo, 0).as_code(), "BWh");

        // Moscow-ish: cold winter, mild summer, uniform rain -> Df-something.
        let moscow_temps = [
            -10.0, -9.0, -4.0, 5.0, 13.0, 17.0, 19.0, 16.5, 11.0, 4.5, -2.0, -7.5,
        ];
        let moscow_rain = [
            50.0, 42.0, 38.0, 42.0, 55.0, 75.0, 90.0, 82.0, 68.0, 60.0, 55.0, 52.0,
        ];
        let moscow = single_cell_field(&moscow_temps, &moscow_rain);
        let code = koppen_code(&moscow, 0);
        assert_eq!(code.group, 'D');
        assert!(code.as_code().starts_with("Df"), "code {}", code.as_code());

        // Polar ice cap: EF.
        let ice_temps = [-30.0_f32; 12];
        let ice_rain = [10.0_f32; 12];
        let ice = single_cell_field(&ice_temps, &ice_rain);
        assert_eq!(koppen_code(&ice, 0).as_code(), "EF");
    }

    #[test]
    fn ecotone_margin_flags_boundary_cells() {
        let on_boundary = ecotone_margin(12.0, 0.35);
        assert!(on_boundary < 0.05, "boundary margin {on_boundary}");

        let centred = ecotone_margin(8.5, 0.35);
        assert!(centred > 0.6, "centre margin {centred}");

        // Infinite dryness saturates the humidity axis, so the margin
        // falls back to wherever the temperature axis sits.
        let bone_dry = ecotone_margin(20.0, f64::INFINITY);
        assert!(bone_dry > 0.5 && bone_dry <= 1.0);
    }
}
