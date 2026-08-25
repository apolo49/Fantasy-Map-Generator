//! Legend note generation (JS `notes.push` producers, headless).
//!
//! Notes are pure flavor text attached to markers and capitals. All rolls
//! run on an **isolated child RNG stream** derived from the map seed plus a
//! `"notes"` tag, so adding or editing notes never perturbs the geometry
//! digest (determinism harness stays green regardless of note content).
//!
//! Scope covers the marker types with meaningful legends; remaining
//! markers get id-only stubs so save-format ids stay stable.

use rand::Rng;
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::entities::Note;
use crate::modules::names::NameGenerator;
use crate::pack::Pack;

/// Derive the isolated notes stream from the map seed (JS derives child
/// entropy from the `seed` string; we hash the bytes with a domain tag).
#[must_use]
pub fn child_seed(seed: &[u8; 32], tag: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (i, byte) in seed.iter().enumerate() {
        out[i] = byte ^ tag.as_bytes()[i % tag.len()];
    }
    for i in 0..32 {
        out[i] = out[i].rotate_left(3) ^ out[(i + 7) % 32];
    }
    out
}

/// Generate legend notes for markers and capitals; fills `pack.notes`.
pub fn generate_notes(pack: &mut Pack, map_seed: [u8; 32]) {
    let mut rng = StdRng::from_seed(child_seed(&map_seed, "notes"));
    let mut names = NameGenerator::new();
    let mut notes: Vec<Note> = Vec::new();

    for marker in pack.markers.iter().skip(1) {
        let cell = marker.cell as usize;
        let proper = label_proper(pack, cell, &mut names, &mut rng);
        let id = format!("marker{}", marker.index);

        let note = match marker.marker_type.as_str() {
            "volcanoes" => Note {
                id,
                name: proper,
                legend: format!(
                    "A smoking volcano. Height: {}.",
                    friendly_height(pack, cell)
                ),
            },
            "hot-springs" => Note {
                id,
                name: format!("{proper} Hot Springs"),
                legend: format!(
                    "Geothermal springs with naturally heated water. Average temperature is {}.",
                    gauss_text(&mut rng, 35.0, 15.0)
                ),
            },
            "water-sources" => Note {
                id,
                name: format!("{proper} {}", pick_str(&mut rng, WATER_SOURCE_TYPES)),
                legend: "A legendary water source whispered about in ancient tales.".to_string(),
            },
            "mines" => Note {
                id,
                name: format!("{proper} {} mine", pick_str(&mut rng, MINE_RESOURCES)),
                legend: format!(
                    "A mining town living off the nearby {} vein.",
                    pick_str(&mut rng, MINE_RESOURCES)
                ),
            },
            "bridges" => Note {
                id,
                name: format!("{proper} Bridge"),
                legend: "A well-trodden bridge spanning the river.".to_string(),
            },
            "inns" => Note {
                id,
                name: format!("The {} Inn", pick_str(&mut rng, INN_ADJECTIVES)),
                legend: "A cozy roadside inn for weary travelers.".to_string(),
            },
            "lighthouses" => Note {
                id,
                name: format!("{proper} Lighthouse"),
                legend: "A beacon guiding ships through dangerous waters.".to_string(),
            },
            "waterfalls" => Note {
                id,
                name: format!("{proper} Waterfall"),
                legend: pick_str(&mut rng, WATERFALL_DESCRIPTIONS).to_string(),
            },
            "battlefields" => {
                let campaign = pack
                    .states
                    .iter()
                    .skip(1)
                    .find_map(|s| s.campaigns.first().map(|c| c.name.clone()))
                    .unwrap_or_else(|| "an old war".to_string());
                Note {
                    id,
                    name: format!("{proper} Battlefield"),
                    legend: format!("Site of a historical battle during {campaign}."),
                }
            }
            "dungeons" => Note {
                id,
                name: "Dungeon".to_string(),
                legend: "An undiscovered dungeon waiting to be explored.".to_string(),
            },
            "lake-monsters" | "sea-monsters" | "hill-monsters" => Note {
                id,
                name: format!("{proper} Monster"),
                legend: format!("Locals tell of a monstrous creature near {proper}."),
            },
            other => Note {
                id,
                name: capitalize(other),
                legend: format!("{} of note.", capitalize(other)),
            },
        };
        notes.push(note);
    }

    // Capitals get short founding legends.
    for state in pack.states.iter().skip(1) {
        let Some(capital) = pack.burgs.get(state.capital_burg as usize) else {
            continue;
        };
        if !capital.is_capital {
            continue;
        }
        notes.push(Note {
            id: format!("burg{}", capital.index),
            name: capital.name.clone(),
            legend: format!(
                "Capital of {}, seat of the {}.",
                state.full_name,
                pick_str(&mut rng, CAPITAL_SEATS)
            ),
        });
    }

    pack.notes = notes;
    log::info!("notes generated: {}", pack.notes.len());
}

/// Burg name when present, else a culture-base word.
fn label_proper(pack: &Pack, cell: usize, names: &mut NameGenerator, rng: &mut StdRng) -> String {
    let burg_id = pack.cells.burg_ids[cell];
    if burg_id != 0
        && let Some(b) = pack.burgs.get(burg_id as usize)
    {
        return b.name.clone();
    }
    let cid = pack.cells.culture_ids[cell] as usize;
    match pack.cultures.get(cid) {
        Some(c) => names.get_base_short(c.base as usize, rng),
        None => "Unknown".to_string(),
    }
}

fn friendly_height(pack: &Pack, cell: usize) -> String {
    format!("{} m", u16::from(pack.cells.heights[cell]) * 30)
}

fn gauss_text(rng: &mut StdRng, mean: f64, dev: f64) -> String {
    let v = crate::utils::probability_utils::gauss_clamped(rng, mean, dev, 5.0, 100.0, 0);
    format!("{v:.0} °C")
}

fn capitalize(word: &str) -> String {
    word.char_indices()
        .next()
        .map(|(i, c)| {
            let upper: String = c.to_uppercase().collect();
            format!("{}{}", upper, &word[i + c.len_utf8()..])
        })
        .unwrap_or_else(|| word.to_string())
}

const WATER_SOURCE_TYPES: &[&str] = &["Healing Spring", "Purifying Well", "Enchanted Reservoir"];
const MINE_RESOURCES: &[&str] = &["salt", "gold", "silver", "copper", "iron"];
const INN_ADJECTIVES: &[&str] = &["Prancing", "Wandering", "Sleepy", "Gilded"];
const CAPITAL_SEATS: &[&str] = &["Throne", "High Seat", "Great Hall", "Palace"];
const WATERFALL_DESCRIPTIONS: &[&str] = &[
    "A gorgeous waterfall flows here.",
    "An impressive waterfall has cut through the land.",
];

fn pick_str(rng: &mut StdRng, pool: &[&'static str]) -> &'static str {
    pool[rng.random_range(0..pool.len())]
}
