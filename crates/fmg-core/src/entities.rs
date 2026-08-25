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
    /// Palette index assigned round-robin at creation (JS getColors).
    pub color_index: u8,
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
    /// Water-body feature id the port fronts; `0` when not a port
    /// (JS `b.port`).
    pub port: u32,
    /// Settlement class from terrain/ports (JS `getType`): one of
    /// `"Naval"`, `"Lake"`, `"Highland"`, `"River"`, `"Nomadic"`,
    /// `"Hunting"`, `"Generic"`.
    pub burg_type: String,
    /// Always fortified keep (capitals) or probabilistic by population.
    pub citadel: bool,
    /// Defensive walls, probabilistic by population/capital status.
    pub walls: bool,
    /// Market square, probabilistic by population.
    pub plaza: bool,
    /// Temple, boosted under theocracy states (JS `defineBurgFeatures`).
    pub temple: bool,
    /// Shanty town outside walls for large unwalled populations.
    pub shanty: bool,
    /// Inherited arms (JS `b.coa`).
    pub coa: Option<crate::modules::coa::Coa>,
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
    /// Historical campaigns and ongoing wars (JS `campaigns`); wars carry
    /// attacker/defender ids and no end date.
    pub campaigns: Vec<Campaign>,
    /// State form: `"Kingdom"`, `"Republic"` etc.
    pub form: &'static str,
    /// Form display noun (JS `formName`, e.g. `"Grand Duchy"`); empty until
    /// `define_state_forms` runs.
    pub form_name: String,
    /// Display title combining form and name (JS `fullName`).
    pub full_name: String,
    /// Founding culture's type; `"Naval"` states use naval diplomacy/forms.
    pub state_type: CultureType,
    /// Capital cell (JS `center`), anchor for religion/COA lookups.
    pub center_cell: u32,
    /// Total area in square units, filled by `collect_statistics`.
    pub area: f64,
    /// Urban population sum (burgs inside the state).
    pub urban_population: f64,
    /// Rural population sum (cells inside the state).
    pub rural_population: f64,
    /// Burg count inside the state.
    pub burgs_count: u32,
    /// Adjacent state ids (JS `neighbors` set from collectStatistics).
    pub neighbors: Vec<u32>,
    /// Palette index from greedy neighbor-safe assignment (JS assignColors).
    pub color_index: u8,
    /// State arms generated at creation (JS `createStates`).
    pub coa: Option<crate::modules::coa::Coa>,
}

/// A historical campaign or ongoing war (JS campaign objects).
#[derive(Debug, Clone, Default)]
pub struct Campaign {
    /// Display name, e.g. `"Ravian War"`.
    pub name: String,
    /// Start year.
    pub start: u32,
    /// End year; `None` while the conflict is ongoing.
    pub end: Option<u32>,
    /// Attacking state id (wars only).
    pub attacker: Option<u32>,
    /// Defending state id (wars only).
    pub defender: Option<u32>,
}

impl CultureType {
    /// JS string form used for COA type-mapping and save parity.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Generic => "Generic",
            Self::Naval => "Naval",
            Self::River => "River",
            Self::Lake => "Lake",
            Self::Nomadic => "Nomadic",
            Self::Hunting => "Hunting",
            Self::Highland => "Highland",
        }
    }
}

/// One custom military unit definition (JS unit objects in `options.military`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MilitaryUnit {
    /// Display name, e.g. `"Levy"`.
    pub name: String,
    /// Class key: melee/ranged/mounted/machinery/naval/armored/aviation/magical.
    pub class: String,
    /// Share of rural population recruited per cell.
    pub rural_share: f64,
    /// Restricted biomes; empty = any.
    pub biomes: Vec<u8>,
    /// Restricted state ids; empty = any.
    pub states: Vec<i32>,
    /// Restricted culture ids; empty = any.
    pub cultures: Vec<u32>,
    /// Restricted religion ids; empty = any.
    pub religions: Vec<u32>,
    /// Whether regiments of this unit never merge with others.
    pub separate: bool,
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
    /// Spread mode (JS `expansion`): `"global"`, `"culture"`, or `"state"`.
    pub expansion: ReligionExpansion,
    /// Per-type growth rate multiplier (JS `expansionismMap`).
    pub expansionism: f64,
    /// Descent links to older nearby religions (JS `origins`).
    pub origins: Vec<u32>,
}

/// How far a religion may spread (JS `expansion` strings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReligionExpansion {
    /// Spreads anywhere on the map.
    #[default]
    Global,
    /// Confined to cells of its founding culture.
    Culture,
    /// Confined to the bounds of its founding state.
    State,
}

impl ReligionExpansion {
    /// JS string form, used for save-file parity.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Culture => "culture",
            Self::State => "state",
        }
    }
}

/// A land/water route between settlements (JS `routes` entries).
#[derive(Debug, Clone, Default)]
pub struct Route {
    /// Numeric identifier; position inside `Pack::routes`.
    pub index: u32,
    /// Road, trail, or sea route class.
    pub kind: RouteKind,
    /// Land/water feature the route traverses (renderer clips by it).
    pub feature_id: u32,
    /// Ordered pack cells from origin to destination. Point-resampled
    /// polylines are a rendering concern and stay out of core.
    pub cell_path: Vec<u32>,
    /// Burg ids lying along or at the ends of this route.
    pub burgs: Vec<u32>,
}

/// Route classification matching JS route groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RouteKind {
    /// Inter-capital highways (JS group `"roads"`).
    #[default]
    Road,
    /// Town-to-road connector paths (JS group `"trails"`).
    Trail,
    /// Open-water port-to-port lanes (JS group `"searoutes"`).
    Searoute,
}

impl RouteKind {
    /// JS group label for save/render mapping.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Road => "roads",
            Self::Trail => "trails",
            Self::Searoute => "searoutes",
        }
    }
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
    /// Arms derived from the founding burg or state (JS `p.coa`).
    pub coa: Option<crate::modules::coa::Coa>,
    /// Derived shade key: state color mixed by ordinal (JS getMixedColor).
    pub color_index: u8,
}

/// A legend note attached to a map element (JS `notes` entries).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    /// Stable id, e.g. `"marker7"` or `"burg3"`.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Legend body text.
    pub legend: String,
}

/// Military unit formation belonging to a state.
#[derive(Debug, Clone, Default)]
pub struct Regiment {
    /// Numeric identifier.
    pub index: u32,
    /// Owning state id.
    pub state_id: i32,
    /// Pack cell where the regiment musters (army node).
    pub cell: u32,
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
    /// Display name (JS `name`, e.g. `"Ravian Invasion"`).
    pub name: String,
    /// Member cell ids.
    pub cells: Vec<u32>,
}
