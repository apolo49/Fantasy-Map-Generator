//! Faithful religion-name generation (JS `religions-generator.js`
//! approach/base/types/namingMethods/generateMeaning/getDeityName/
//! generateReligionName).
//!
//! Wordlists are transcribed verbatim. `approaches` mirrors the JS trick of
//! expanding weights into a flat array and drawing uniformly (`ra`). Method
//! dispatch returns `(name, expansion)` pairs exactly like the original,
//! including fall-through when a Supreme-based method meets an empty deity.

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{Burg, ReligionExpansion};
use crate::pack::Pack;
use crate::utils::probability_utils::weighted_choice;
use crate::utils::string_utils::{get_adjective, trim_vowels};

/// JS `approach` weights expanded to a uniform draw pool.
const APPROACHES: &[&str] = &[
    "Number",
    "Being",
    "Being",
    "Being",
    "Adjective",
    "Adjective",
    "Adjective",
    "Adjective",
    "Adjective",
    "Color + Animal",
    "Color + Animal",
    "Color + Animal",
    "Color + Animal",
    "Color + Animal",
    "Adjective + Animal",
    "Adjective + Animal",
    "Adjective + Animal",
    "Adjective + Animal",
    "Adjective + Animal",
    "Adjective + Being",
    "Adjective + Being",
    "Adjective + Being",
    "Adjective + Being",
    "Adjective + Being",
    "Adjective + Genitive",
    "Color + Being",
    "Color + Being",
    "Color + Being",
    "Color + Genitive",
    "Color + Genitive",
    "Color + Genitive",
    "Being + of + Genitive",
    "Being + of + Genitive",
    "Being + of the + Genitive",
    "Animal + of + Genitive",
    "Adjective + Being + of + Genitive",
    "Adjective + Being + of + Genitive",
    "Adjective + Animal + of + Genitive",
    "Adjective + Animal + of + Genitive",
];

/// JS `base` wordlists.
const NUMBERS: &[&str] = &[
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven",
    "Twelve",
];
const BEINGS: &[&str] = &[
    "Ancestor",
    "Ancient",
    "Avatar",
    "Brother",
    "Champion",
    "Chief",
    "Council",
    "Creator",
    "Deity",
    "Divine One",
    "Elder",
    "Enlightened Being",
    "Father",
    "Forebear",
    "Forefather",
    "Giver",
    "God",
    "Goddess",
    "Guardian",
    "Guide",
    "Hierach",
    "Lady",
    "Lord",
    "Maker",
    "Master",
    "Mother",
    "Numen",
    "Oracle",
    "Overlord",
    "Protector",
    "Reaper",
    "Ruler",
    "Sage",
    "Seer",
    "Sister",
    "Spirit",
    "Supreme Being",
    "Transcendent",
    "Virgin",
];
const ANIMALS: &[&str] = &[
    "Antelope",
    "Ape",
    "Badger",
    "Basilisk",
    "Bear",
    "Beaver",
    "Bison",
    "Boar",
    "Buffalo",
    "Camel",
    "Cat",
    "Centaur",
    "Cerberus",
    "Chimera",
    "Cobra",
    "Cockatrice",
    "Crane",
    "Crocodile",
    "Crow",
    "Cyclope",
    "Deer",
    "Dog",
    "Direwolf",
    "Drake",
    "Dragon",
    "Eagle",
    "Elephant",
    "Elk",
    "Falcon",
    "Fox",
    "Goat",
    "Goose",
    "Gorgon",
    "Gryphon",
    "Hare",
    "Hawk",
    "Heron",
    "Hippogriff",
    "Horse",
    "Hound",
    "Hyena",
    "Ibis",
    "Jackal",
    "Jaguar",
    "Kitsune",
    "Kraken",
    "Lark",
    "Leopard",
    "Lion",
    "Manticore",
    "Mantis",
    "Marten",
    "Minotaur",
    "Moose",
    "Mule",
    "Narwhal",
    "Owl",
    "Ox",
    "Panther",
    "Pegasus",
    "Phoenix",
    "Python",
    "Rat",
    "Raven",
    "Roc",
    "Rook",
    "Scorpion",
    "Serpent",
    "Shark",
    "Sheep",
    "Snake",
    "Sphinx",
    "Spider",
    "Swan",
    "Tiger",
    "Turtle",
    "Unicorn",
    "Viper",
    "Vulture",
    "Walrus",
    "Wolf",
    "Wolverine",
    "Worm",
    "Wyvern",
    "Yeti",
];
const ADJECTIVES: &[&str] = &[
    "Aggressive",
    "Almighty",
    "Ancient",
    "Beautiful",
    "Benevolent",
    "Big",
    "Blind",
    "Blond",
    "Bloody",
    "Brave",
    "Broken",
    "Brutal",
    "Burning",
    "Calm",
    "Celestial",
    "Cheerful",
    "Crazy",
    "Cruel",
    "Dead",
    "Deadly",
    "Devastating",
    "Distant",
    "Disturbing",
    "Divine",
    "Dying",
    "Eternal",
    "Ethernal",
    "Empyreal",
    "Enigmatic",
    "Enlightened",
    "Evil",
    "Explicit",
    "Fair",
    "Far",
    "Fat",
    "Fatal",
    "Favorable",
    "Flying",
    "Friendly",
    "Frozen",
    "Giant",
    "Good",
    "Grateful",
    "Great",
    "Happy",
    "High",
    "Holy",
    "Honest",
    "Huge",
    "Hungry",
    "Illustrious",
    "Immutable",
    "Ineffable",
    "Infallible",
    "Inherent",
    "Last",
    "Latter",
    "Lost",
    "Loud",
    "Lucky",
    "Mad",
    "Magical",
    "Main",
    "Major",
    "Marine",
    "Mythical",
    "Mystical",
    "Naval",
    "New",
    "Noble",
    "Old",
    "Otherworldly",
    "Patient",
    "Peaceful",
    "Pregnant",
    "Prime",
    "Proud",
    "Pure",
    "Radiant",
    "Resplendent",
    "Sacred",
    "Sacrosanct",
    "Sad",
    "Scary",
    "Secret",
    "Selected",
    "Serene",
    "Severe",
    "Silent",
    "Sleeping",
    "Slumbering",
    "Sovereign",
    "Strong",
    "Sunny",
    "Superior",
    "Supernatural",
    "Sustainable",
    "Transcendent",
    "Transcendental",
    "Troubled",
    "Unearthly",
    "Unfathomable",
    "Unhappy",
    "Unknown",
    "Unseen",
    "Waking",
    "Wild",
    "Wise",
    "Worried",
    "Young",
];
const GENITIVES: &[&str] = &[
    "Cold",
    "Day",
    "Death",
    "Doom",
    "Fate",
    "Fire",
    "Fog",
    "Frost",
    "Gates",
    "Heaven",
    "Home",
    "Ice",
    "Justice",
    "Life",
    "Light",
    "Lightning",
    "Love",
    "Nature",
    "Night",
    "Pain",
    "Snow",
    "Springs",
    "Summer",
    "Thunder",
    "Time",
    "Victory",
    "War",
    "Winter",
];
const THE_GENITIVES: &[&str] = &[
    "Abyss",
    "Blood",
    "Dawn",
    "Earth",
    "East",
    "Eclipse",
    "Fall",
    "Harvest",
    "Moon",
    "North",
    "Peak",
    "Rainbow",
    "Sea",
    "Sky",
    "South",
    "Stars",
    "Storm",
    "Sun",
    "Tree",
    "Underworld",
    "West",
    "Wild",
    "Word",
    "World",
];
const COLORS: &[&str] = &[
    "Amber",
    "Black",
    "Blue",
    "Bright",
    "Bronze",
    "Brown",
    "Coral",
    "Crimson",
    "Dark",
    "Emerald",
    "Golden",
    "Green",
    "Grey",
    "Indigo",
    "Lavender",
    "Light",
    "Magenta",
    "Maroon",
    "Orange",
    "Pink",
    "Plum",
    "Purple",
    "Red",
    "Ruby",
    "Sapphire",
    "Teal",
    "Turquoise",
    "White",
    "Yellow",
];

/// Uniform pick from a plain list (JS `ra`).
fn ra<'a>(rng: &mut StdRng, list: &[&'a str]) -> &'a str {
    list[rng.random_range(0..list.len())]
}

/// Compose a divine "meaning" phrase (JS `generateMeaning`).
#[must_use]
pub fn generate_meaning(rng: &mut StdRng) -> String {
    match ra(rng, APPROACHES) {
        "Number" => ra(rng, NUMBERS).to_string(),
        "Being" => ra(rng, BEINGS).to_string(),
        "Adjective" => ra(rng, ADJECTIVES).to_string(),
        "Color + Animal" => format!("{} {}", ra(rng, COLORS), ra(rng, ANIMALS)),
        "Adjective + Animal" => format!("{} {}", ra(rng, ADJECTIVES), ra(rng, ANIMALS)),
        "Adjective + Being" => format!("{} {}", ra(rng, ADJECTIVES), ra(rng, BEINGS)),
        "Adjective + Genitive" => format!("{} {}", ra(rng, ADJECTIVES), ra(rng, GENITIVES)),
        "Color + Being" => format!("{} {}", ra(rng, COLORS), ra(rng, BEINGS)),
        "Color + Genitive" => format!("{} {}", ra(rng, COLORS), ra(rng, GENITIVES)),
        "Being + of + Genitive" => format!("{} of {}", ra(rng, BEINGS), ra(rng, GENITIVES)),
        "Being + of the + Genitive" => {
            format!("{} of the {}", ra(rng, BEINGS), ra(rng, THE_GENITIVES))
        }
        "Animal + of + Genitive" => format!("{} of {}", ra(rng, ANIMALS), ra(rng, GENITIVES)),
        "Adjective + Being + of + Genitive" => format!(
            "{} {} of {}",
            ra(rng, ADJECTIVES),
            ra(rng, BEINGS),
            ra(rng, GENITIVES)
        ),
        _ => format!(
            "{} {} of {}",
            ra(rng, ADJECTIVES),
            ra(rng, ANIMALS),
            ra(rng, GENITIVES)
        ),
    }
}

/// Supreme deity name (JS `getDeityName`): `"{culture}, The {meaning}"`.
///
/// `culture_word` comes from the founding culture's name base.
#[must_use]
pub fn get_deity_name(culture_word: &str, rng: &mut StdRng) -> String {
    format!("{culture_word}, The {}", generate_meaning(rng))
}

/// Weighted type nouns per form (JS `types`).
fn type_nouns(form: &str) -> &'static [(&'static str, u32)] {
    match form {
        "Shamanism" => &[
            ("Beliefs", 3),
            ("Shamanism", 2),
            ("Druidism", 1),
            ("Spirits", 1),
        ],
        "Animism" => &[("Spirits", 3), ("Beliefs", 1)],
        "Polytheism" => &[("Deities", 3), ("Faith", 1), ("Gods", 1), ("Pantheon", 1)],
        "Ancestor Worship" => &[("Beliefs", 1), ("Forefathers", 2), ("Ancestors", 2)],
        "Nature Worship" => &[("Beliefs", 3), ("Druids", 1)],
        "Totemism" => &[("Beliefs", 2), ("Totems", 2), ("Idols", 1)],
        "Monotheism" => &[("Religion", 2), ("Church", 3), ("Faith", 1)],
        "Dualism" => &[("Religion", 3), ("Faith", 1), ("Cult", 1)],
        "Pantheism" => &[("Religion", 1), ("Faith", 1)],
        "Non-theism" => &[("Beliefs", 3), ("Spirits", 1)],
        "Cult" => &[
            ("Cult", 4),
            ("Sect", 2),
            ("Arcanum", 1),
            ("Order", 1),
            ("Worship", 1),
        ],
        "Dark Cult" => &[
            ("Cult", 2),
            ("Blasphemy", 1),
            ("Circle", 1),
            ("Coven", 1),
            ("Idols", 1),
            ("Occultism", 1),
        ],
        "Sect" => &[("Sect", 3), ("Society", 1)],
        _ => &[
            ("Heresy", 3),
            ("Sect", 2),
            ("Apostates", 1),
            ("Brotherhood", 1),
            ("Circle", 1),
            ("Dissent", 1),
            ("Dissenters", 1),
            ("Iconoclasm", 1),
            ("Schism", 1),
            ("Society", 1),
        ],
    }
}

/// Weighted naming methods per religion type (JS `namingMethods`).
fn naming_methods(religion_type: &str) -> &'static [(&'static str, u32)] {
    match religion_type {
        "Folk" => &[("Culture + type", 1)],
        "Organized" => &[
            ("Random + type", 3),
            ("Random + ism", 1),
            ("Supreme + ism", 5),
            ("Faith of + Supreme", 5),
            ("Place + ism", 1),
            ("Culture + ism", 2),
            ("Place + ian + type", 6),
            ("Culture + type", 4),
        ],
        "Cult" => &[
            ("Burg + ian + type", 2),
            ("Random + ian + type", 1),
            ("Type + of the + meaning", 2),
        ],
        _ => &[
            ("Burg + ian + type", 3),
            ("Random + ism", 3),
            ("Random + ian + type", 2),
            ("Type + of the + meaning", 1),
        ],
    }
}

/// First word of the place at `center`: burg name or state name,
/// optionally adjectivized (JS `place(adj)`).
fn place_name(pack: &Pack, center: usize, adjective: bool, rng: &mut StdRng) -> String {
    let base = {
        let burg_id = pack.cells.burg_ids[center];
        let raw = if burg_id != 0 {
            pack.burgs
                .get(burg_id as usize)
                .map_or("", |b: &Burg| b.name.as_str())
                .to_string()
        } else {
            let state_id = pack.cells.state_ids[center];
            pack.states
                .get(usize::try_from(state_id.max(0)).unwrap_or(0))
                .map_or(String::new(), |s| s.name.clone())
        };
        // JS takes the first comma/space-separated token.
        raw.split([' ', ',']).next().unwrap_or_default().to_string()
    };
    if adjective {
        get_adjective(&base, rng)
    } else {
        base
    }
}

/// Context needed to resolve place/culture references while naming.
pub struct NameContext<'a> {
    /// Pack providing burg/state lookups at the center cell.
    pub pack: &'a Pack,
    /// Short culture-base word (JS `random()`).
    pub culture_word: &'a str,
    /// Long culture name (JS `culture`).
    pub culture_name: &'a str,
    /// The religion's center pack cell.
    pub center: usize,
}

/// Generate a religion name and its implied expansion mode
/// (JS `generateReligionName`).
///
/// # Arguments
/// * `religion_type` - `"Organized" | "Cult" | "Heresy" | "Folk"` (selects
///   the method pool)
/// * `form` - the specified form (selects the type-noun pool)
/// * `deity` - already-built supreme deity string (may be empty)
#[allow(clippy::too_many_arguments)]
pub fn generate_religion_name(
    ctx: &NameContext<'_>,
    religion_type: &str,
    form: &str,
    deity: &str,
    rng: &mut StdRng,
) -> (String, ReligionExpansion) {
    let pack = ctx.pack;
    let center = ctx.center;
    let noun = weighted_choice(rng, type_nouns(form))
        .copied()
        .unwrap_or("Beliefs");
    let supreme_first_word = deity
        .split([',', ' '])
        .find(|w| !w.is_empty())
        .unwrap_or("");
    let random_word = ctx.culture_word.to_string();
    let culture_name = ctx.culture_name;

    let method = weighted_choice(rng, naming_methods(religion_type))
        .copied()
        .unwrap_or("Random + ism");

    match method {
        "Random + type" => (format!("{random_word} {noun}"), ReligionExpansion::Global),
        "Random + ism" => (
            format!("{}ism", trim_vowels(&random_word, 3)),
            ReligionExpansion::Global,
        ),
        "Supreme + ism" if !deity.is_empty() => (
            format!("{}ism", trim_vowels(supreme_first_word, 3)),
            ReligionExpansion::Global,
        ),
        "Faith of + Supreme" if !deity.is_empty() => {
            const VESSELS: &[&str] = &["Faith", "Way", "Path", "Word", "Witnesses"];
            (
                format!("{} of {}", ra(rng, VESSELS), supreme_first_word),
                ReligionExpansion::Global,
            )
        }
        "Place + ism" => (
            format!("{}ism", place_name(pack, center, false, rng)),
            ReligionExpansion::State,
        ),
        "Culture + ism" => (
            format!("{}ism", trim_vowels(culture_name, 3)),
            ReligionExpansion::Culture,
        ),
        "Place + ian + type" => (
            format!("{} {noun}", place_name(pack, center, true, rng)),
            ReligionExpansion::State,
        ),
        "Culture + type" => (format!("{culture_name} {noun}"), ReligionExpansion::Culture),
        "Burg + ian + type" => (
            format!("{} {noun}", place_name(pack, center, true, rng)),
            ReligionExpansion::Global,
        ),
        "Random + ian + type" => (
            format!("{} {noun}", get_adjective(&random_word, rng)),
            ReligionExpansion::Global,
        ),
        "Type + of the + meaning" => (
            format!("{noun} of the {}", generate_meaning(rng)),
            ReligionExpansion::Global,
        ),
        _ => (
            format!("{}ism", trim_vowels(&random_word, 3)),
            ReligionExpansion::Global,
        ),
    }
}
