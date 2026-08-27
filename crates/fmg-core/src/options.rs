//! Map generation options (partial port of the JS options dialog state).
//!
//! Only the subset consumed by the current pipeline is modeled; dialog
//! fields arrive alongside their Phase 4 UI counterparts.

/// User-adjustable generation settings.
#[derive(Debug, Clone)]
pub struct Options {
    /// Historical era label shown on the map, e.g. `"Iron Age"`.
    pub era: String,
    /// Abbreviated era label, e.g. `"IA"`.
    pub era_short: String,
    /// Unit type names enabled for military generation.
    /// Custom military roster (JS `options.military`); empty = default roster.
    pub military_unit_types: Vec<crate::entities::MilitaryUnit>,
    /// Whether pinned notes render on the map.
    pub pin_notes: bool,
    /// Whether burg previews show before placement completes.
    pub show_burg_preview: bool,
    /// State label rendering mode (`"full"`, `"short"`, ...).
    pub state_label_mode: String,
    /// Equator temperature in degrees Celsius (JS randomization center).
    pub equator_temperature_celsius: i8,
    /// North pole temperature in degrees Celsius.
    pub north_pole_temperature_celsius: i8,
    /// South pole temperature in degrees Celsius.
    pub south_pole_temperature_celsius: i8,
    /// Population above which a burg is considered a village.
    pub village_max_population: u16,
    /// In-world calendar year.
    pub calendar_year: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            era: String::new(),
            era_short: String::new(),
            military_unit_types: Vec::new(),
            pin_notes: false,
            show_burg_preview: false,
            state_label_mode: String::from("name"),
            // Project-tuned climate frame (JS centers were 25/-25/-15).
            equator_temperature_celsius: 29,
            north_pole_temperature_celsius: -20,
            south_pole_temperature_celsius: -44,
            village_max_population: 2_000,
            calendar_year: 1_000,
        }
    }
}

impl Options {
    /// Canvas dimensions of the generation graph in abstract units.
    ///
    /// The JavaScript build reads these from the browser window size;
    /// until window management exists the historical default applies
    /// (1509 x 1326).
    #[must_use]
    pub fn graph_dimensions() -> [u32; 2] {
        const DEFAULT_GRAPH_WIDTH: u32 = 1509;
        const DEFAULT_GRAPH_HEIGHT: u32 = 1326;
        [DEFAULT_GRAPH_WIDTH, DEFAULT_GRAPH_HEIGHT]
    }
}

/// Knobs the generation pipeline reads that the JavaScript build pulls
/// from dialog inputs; values mirror the browser defaults.
#[derive(Debug, Clone)]
pub struct GenerationOptions {
    /// Lake depth threshold below which depressions stay dry
    /// (JS `lakeElevationLimitOutput`, default 80 = feature disabled).
    pub lake_elevation_limit: u8,
    /// Sea-level-to-mountain height curve exponent (JS
    /// `heightExponentInput`, default 1.5).
    pub height_exponent: f64,
    /// Edge wrapping and polar convergence configuration.
    pub edge_policy: crate::edge_policy::EdgePolicy,
    /// Orbital calendar driving seasonality; Earth by default, fully
    /// configurable for alien worlds.
    pub calendar: crate::climate::WorldCalendar,
    /// Number of cultures to generate.
    pub culture_count: u32,
    /// Number of states to generate.
    pub state_count: u32,
    /// Expansion size variety multiplier.
    pub size_variety: f64,
    /// Provinces ratio per state.
    pub provinces_ratio: f64,
    /// Whether town count is derived from suitability (JS auto mode).
    pub religions_number: u32,
    pub burgs_auto: bool,
    /// Iteration budget for the depression-filling pass in river
    /// generation (JS `resolveDepressionsSteps`, default 250).
    pub depression_resolution_steps: u32,
}

impl Default for GenerationOptions {
    fn default() -> Self {
        Self {
            lake_elevation_limit: 80,
            height_exponent: 1.5,
            edge_policy: crate::edge_policy::EdgePolicy::full(),
            calendar: crate::climate::WorldCalendar::earth(),
            culture_count: 10_000,
            state_count: 3_000,
            size_variety: 4.0,
            provinces_ratio: 20.0,
            burgs_auto: true,
            religions_number: 200,
            depression_resolution_steps: 250,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_dimensions_use_documented_defaults() {
        assert_eq!(Options::graph_dimensions(), [1509, 1326]);
    }

    #[test]
    fn defaults_are_sensible() {
        let options = Options::default();
        assert_eq!(options.equator_temperature_celsius, 29);
        assert_eq!(options.north_pole_temperature_celsius, -20);
        assert_eq!(options.south_pole_temperature_celsius, -44);
        assert!(options.military_unit_types.is_empty());
    }
}
