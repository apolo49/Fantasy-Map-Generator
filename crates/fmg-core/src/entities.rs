//! Cultural layer entity types.
//!
//! These structs mirror the anonymous JS objects produced by the
//! cultural generators. All are pure data — no rendering concerns.
//!
//! Decoupling note: the JavaScript originals carry hex colours and
//! emblem shapes; those live outside the core keyed by entity ids.

/// How a culture makes its living; drives expansion penalties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CultureType {
    /// Default expansion rate.
    #[default]
    Generic,
    /// Reduced water crossing penalty, boosted coastal growth.
    Naval,
    /// No river-crossing penalty, penalty away from rivers.
    River,
    /// High growth in flat open biomes, penalty near coasts/forests.
    Nomadic,
    /// High penalty outside native biomes.
    Hunting,
    /// No hill/mountain penalty, high for other elevations.
    Highland,
    /// Low water-crossing penalty, high growth near large lakes.
    Lake,
}

/// Base expansionism multiplier per culture type (JS `defineCultureExpansionism`).
#[must_use]
pub fn culture_type_base_expansionism(culture_type: CultureType) -> f64 {
    match culture_type {
        CultureType::Generic => 1.0,
        CultureType::Lake => 0.8,
        CultureType::Naval => 1.5,
        CultureType::River => 0.9,
        CultureType::Nomadic => 1.5,
        CultureType::Hunting => 0.7,
        CultureType::Highland => 1.2,
    }
}

/// One cultural group with its own naming base and expansion behaviour.
#[derive(Debug, Clone, Default)]
pub struct Culture {
    /// Numeric identifier; position inside `Pack::cultures`.
    pub index: u32,
    /// Display name, e.g. `"Nordic"`.
    pub name: String,
    /// Index into [`crate::modules::names::NAME_BASES`].
    pub base: u32,
    /// How this culture sustains itself.
    pub culture_type: CultureType,
    /// Expansion speed multiplier from generation options.
    pub expansionism: f64,
    /// Grid cell where the culture originated.
    pub center_cell: u32,
    /// Parent cultures this one descends from.
    pub origins: Vec<u32>,
}

/// A settlement: capital or town.
#[derive(Debug, Clone, Default)]
pub struct Burg {
    /// Numeric identifier; position inside `Pack::burgs`.
    pub index: u32,
    /// Pack cell this burg occupies.
    pub cell: u32,
    /// Display name.
    pub name: String,
    /// Owning culture id.
    pub culture_id: u32,
    /// Owning state id; `-1` for neutral burgs.
    pub state_id: i32,
    /// Geographic feature the burg sits on.
    pub feature_id: u32,
    /// Capital of its state.
    pub is_capital: bool,
    /// Population estimate.
    pub population: f64,
}

/// An organized political territory.
#[derive(Debug, Clone, Default)]
pub struct State {
    /// Numeric identifier; position inside `Pack::states`.
    pub index: u32,
    /// Display name.
    pub name: String,
    /// Dominant culture id.
    pub culture_id: u32,
    /// Expansion speed multiplier.
    pub expansionism: f64,
    /// Id of the capital burg.
    pub capital_burg: u32,
    /// Number of cells claimed by this state.
    pub cells_count: u32,
    /// Bilateral diplomatic relations (JS `generateDiplomacy`).
    pub diplomacy: Vec<(i32, DiplomacyRelation)>,
    /// Campaign/lore text (JS `generateCampaigns`).
    pub campaign: String,
    /// State form: `"Kingdom"`, `"Republic"` etc.
    pub form: &'static str,
}

/// Bilateral relation between two states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiplomacyRelation {
    #[default]
    Neutral,
    Enemy,
    Rival,
    Suspicious,
    Friendly,
    Ally,
    Suzerain,
    Tributary,
}

impl DiplomacyRelation {
    /// Human-readable label matching JS naming.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "Neutral",
            Self::Enemy => "Enemy",
            Self::Rival => "Rival",
            Self::Suspicious => "Suspicious",
            Self::Friendly => "Friendly",
            Self::Ally => "Ally",
            Self::Suzerain => "Suzerain",
            Self::Tributary => "Tributary",
        }
    }
}

/// Organized belief system with territorial presence.
#[derive(Debug, Clone, Default)]
pub struct Religion {
    /// Numeric identifier.
    pub index: u32,
    /// Display name.
    pub name: String,
    /// Type: `"Organized"`, `"Heresy"`, `"Cult"`, or `"Folk"`.
    pub religion_type: String,
    /// Form: e.g. `"Polytheism"`, `"Dualism"`.
    pub form: String,
    /// Supreme deity description.
    pub deity: String,
    /// Id of the culture that spawned it.
    pub culture_id: u32,
    /// Center cell for expansion.
    pub center_cell: u32,
    /// Colour key for rendering.
    pub color_index: u32,
    /// Number of cells claimed.
    pub cells_count: u32,
}

/// Administrative subdivision within a state.
#[derive(Debug, Clone, Default)]
pub struct Province {
    /// Numeric identifier.
    pub index: u32,
    /// Display name.
    pub name: String,
    /// Owning state id.
    pub state_id: u32,
    /// Furthest-from-border cell for label placement.
    pub pole_cell: u32,
    /// Member burgs.
    pub burgs: Vec<u32>,
    /// Province area in square units.
    pub area: f64,
    /// Population estimate.
    pub population: f64,
}

/// Military unit formation belonging to a state.
#[derive(Debug, Clone, Default)]
pub struct Regiment {
    /// Numeric identifier.
    pub index: u32,
    /// Owning state id.
    pub state_id: i32,
    /// Unit type, e.g. `"Infantry"`, `"Cavalry"`, `"Elephants"`.
    pub unit_type: String,
    /// Number of troops.
    pub troops: u32,
    /// Total attack strength.
    pub attack: f64,
    /// Total defense strength.
    pub defense: f64,
}

/// A point-of-interest marker on the map.
#[derive(Debug, Clone, Default)]
pub struct Marker {
    /// Numeric identifier.
    pub index: u32,
    /// Pack cell placement.
    pub cell: u32,
    /// Marker kind (e.g. ruins, oasis, mine).
    pub marker_type: String,
    /// Display icon key for the renderer.
    pub icon: String,
}

/// A climate/biome overlay zone.
#[derive(Debug, Clone, Default)]
pub struct Zone {
    /// Numeric identifier.
    pub index: u32,
    /// Zone kind, e.g. `"Climate"`, `"Biome"`.
    pub zone_kind: String,
    /// Member cell ids.
    pub cells: Vec<u32>,
}
