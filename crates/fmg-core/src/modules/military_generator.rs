//! Military generation: state forces distributed into regiments.
//!
//! Port of `military-generator.js` (lean form). Per-state alert rates derive
//! from expansion/diplomacy/neighbor pressure exactly as JS; rural cells then
//! raise platoons per unit type subject to `passUnitLimits` gates, terrain
//! modifiers, and naval shore requirements. The JS quadtree regiment merge is
//! approximated by dropping sub-threshold platoons and keeping one regiment
//! per surviving node — adequate until the D4 performance/polish pass.
//!
//! Uses the classic default unit roster (`getDefaultOptions`); custom rosters
/// land with the options dialog milestone.
pub const SEA_LEVEL_MIL: u8 = 20;

use crate::entities::{DiplomacyRelation, Regiment};
use crate::pack::Pack;
use crate::utils::number_utils::round_to;
use crate::utils::probability_utils::chance;

use rand::Rng;
use rand::rngs::StdRng;

/// `(name, class, share-of-rural-population)` — JS default roster.
const UNITS: &[(&str, &str, f64)] = &[
    ("Levy", "melee", 0.04),
    ("Archers", "ranged", 0.02),
    ("Infantry", "armored", 0.02),
    ("Cavalry", "mounted", 0.01),
    ("Artillery", "machinery", 0.005),
];

/// Build the default roster as full unit definitions.
#[must_use]
pub fn default_roster() -> Vec<crate::entities::MilitaryUnit> {
    UNITS
        .iter()
        .map(|(name, class, share)| crate::entities::MilitaryUnit {
            name: (*name).to_string(),
            class: (*class).to_string(),
            rural_share: *share,
            ..Default::default()
        })
        .collect()
}

/// Real `passUnitLimits` gate (JS): empty restriction lists allow all.
fn pass_unit_limits(
    unit: &crate::entities::MilitaryUnit,
    biome: u8,
    state: i32,
    culture: u32,
    religion: u32,
) -> bool {
    if !unit.biomes.is_empty() && !unit.biomes.contains(&biome) {
        return false;
    }
    if !unit.states.is_empty() && !unit.states.contains(&state) {
        return false;
    }
    if !unit.cultures.is_empty() && !unit.cultures.contains(&culture) {
        return false;
    }
    if !unit.religions.is_empty() && !unit.religions.contains(&religion) {
        return false;
    }
    true
}

/// State-class modifier per unit class (JS `stateModifier`).
fn state_modifier(class: &str, culture_type: crate::entities::CultureType) -> f64 {
    use crate::entities::CultureType as CT;
    match (class, culture_type) {
        (_, CT::Generic) => 1.0,
        ("melee", CT::Nomadic) => 0.5,
        ("melee", CT::Highland) => 1.2,
        ("melee", CT::Naval) => 0.7,
        ("melee", CT::Hunting) => 1.2,
        ("melee", CT::River) => 1.1,
        ("ranged", CT::Nomadic) => 0.9,
        ("ranged", CT::Highland) => 1.3,
        ("ranged", CT::Naval) => 0.8,
        ("ranged", CT::Hunting) => 2.0,
        ("ranged", CT::River) => 0.8,
        ("mounted", CT::Nomadic) => 2.3,
        ("mounted", CT::Highland) => 0.6,
        ("mounted", CT::Lake) => 0.7,
        ("mounted", CT::Naval) => 0.3,
        ("mounted", CT::Hunting) => 0.7,
        ("mounted", CT::River) => 0.8,
        ("machinery", CT::Nomadic) => 0.8,
        ("machinery", CT::Highland) => 1.4,
        ("machinery", CT::Lake) => 1.1,
        ("machinery", CT::Naval) => 1.4,
        ("machinery", CT::Hunting) => 0.4,
        ("machinery", CT::River) => 1.1,
        ("naval", CT::Nomadic | CT::Highland) => 0.5,
        ("naval", CT::Lake) => 1.2,
        ("naval", CT::Naval) => 1.8,
        ("naval", CT::Hunting) => 0.7,
        ("naval", CT::River) => 1.2,
        ("armored", CT::Highland) => 0.5,
        ("armored", CT::Hunting) => 0.7,
        ("armored", CT::River) => 1.1,
        _ => 1.0,
    }
}

/// Terrain bucket for a cell (JS `getType`).
fn terrain_of(pack: &Pack, cell: usize) -> &'static str {
    let biome = pack.cells.biome_ids[cell];
    if (1..=4).contains(&biome) {
        return "nomadic";
    }
    if matches!(biome, 7 | 8 | 9 | 12) {
        return "wetland";
    }
    if pack.cells.heights[cell] >= 70 {
        return "highland";
    }
    "generic"
}

/// Cell-terrain modifier per unit class (JS `cellTypeModifier`).
fn cell_modifier(terrain: &str, class: &str) -> f64 {
    match (terrain, class) {
        ("nomadic", "melee") => 0.2,
        ("nomadic", "ranged") => 0.5,
        ("nomadic", "mounted") => 3.0,
        ("nomadic", "machinery") => 0.4,
        ("nomadic", "naval") => 0.3,
        ("nomadic", "armored") => 1.6,
        ("wetland", "melee") => 0.8,
        ("wetland", "ranged") => 2.0,
        ("wetland", "mounted") => 0.3,
        ("wetland", "machinery") => 1.2,
        ("wetland", "armored") => 0.2,
        ("highland", "melee") => 1.2,
        ("highland", "ranged") => 1.6,
        ("highland", "mounted") => 0.3,
        ("highland", "machinery") => 3.0,
        ("highland", "armored") => 0.8,
        _ => 1.0,
    }
}

/// Generate all regiments; fills `pack.military`.
///
/// # Arguments
///
/// * `pack` - Populated pack (states need statistics and diplomacy)
/// * `rng` - Deterministic RNG
#[allow(clippy::too_many_lines)]
pub fn generate_military(
    pack: &mut Pack,
    roster: &[crate::entities::MilitaryUnit],
    rng: &mut StdRng,
) {
    // -- Alert rate per state --
    let valid: Vec<usize> = (1..pack.states.len())
        .filter(|&i| pack.states[i].area > 0.0)
        .collect();
    let expn: f64 = valid.iter().map(|&i| pack.states[i].expansionism).sum();
    let area: f64 = valid.iter().map(|&i| pack.states[i].area).sum();

    let mut alerts: Vec<f64> = vec![1.0; pack.states.len()];
    for &i in &valid {
        let state = &pack.states[i];
        let expansion_rate = if area > 0.0 && expn > 0.0 {
            ((state.expansionism / expn / (state.area / area)) * 10.0).round() / 10.0
        } else {
            1.0
        };
        let has_enemy = state
            .diplomacy
            .iter()
            .any(|(_, r)| *r == DiplomacyRelation::Enemy);
        let diplomacy_rate = if has_enemy {
            1.0
        } else if state
            .diplomacy
            .iter()
            .any(|(_, r)| *r == DiplomacyRelation::Rival)
        {
            0.8
        } else if state
            .diplomacy
            .iter()
            .any(|(_, r)| *r == DiplomacyRelation::Suspicious)
        {
            0.5
        } else {
            0.1
        };
        let neighbors_rate_raw = state.neighbors.iter().fold(0.5_f64, |acc, &n| {
            acc + if n == 0 { 0.0 } else { -0.1 } // neutral neighbors calm borders
        });
        let neighbors_rate = neighbors_rate_raw.clamp(0.3, 3.0);
        alerts[i] = (expansion_rate * diplomacy_rate * neighbors_rate).clamp(0.1, 5.0);
    }

    let mut regiments: Vec<Regiment> = vec![Regiment::default()];
    let mut index = 1_u32;

    for &si in &valid {
        let state_culture = pack.states[si].culture_id;
        let state_form = pack.states[si].form;
        let state_type = pack.states[si].state_type;
        let state_center = pack.states[si].center_cell as usize;
        let center_religion = pack.cells.religion_ids[state_center];
        let center_feature = pack.cells.feature_ids[state_center];
        let alert = alerts[si];
        let si_i32 = i32::try_from(si).unwrap_or(i16::MAX as i32);

        let owned_cells: Vec<usize> = (0..pack.cells.len())
            .filter(|&c| {
                pack.cells.state_ids[c] == si as i16 && pack.cells.rural_population[c] > 0.0
            })
            .collect();
        for &cell in &owned_cells {
            let rural_pop = f64::from(pack.cells.rural_population[cell]);

            let biome = pack.cells.biome_ids[cell];
            let culture = pack.cells.culture_ids[cell];
            let religion = pack.cells.religion_ids[cell];

            let mut modifier = rural_pop / 100.0;
            if culture != state_culture {
                modifier /= if state_form == "Union" { 1.2 } else { 2.0 };
            }
            if religion != center_religion {
                modifier /= if state_form == "Theocracy" { 2.2 } else { 1.4 };
            }
            if pack.cells.feature_ids[cell] != center_feature && !chance(0.9, rng) {
                modifier /= if state_type == crate::entities::CultureType::Naval {
                    1.2
                } else {
                    1.8
                };
            }
            let terrain = terrain_of(pack, cell);

            for unit in roster {
                if !pass_unit_limits(unit, biome, si_i32, culture, religion) {
                    continue;
                }
                let name: &str = &unit.name;
                let class: &str = &unit.class;
                let modified_share = unit.rural_share;
                if class == "naval" && pack.cells.haven_cells[cell] == 0 {
                    continue;
                }
                let cell_mod = cell_modifier(terrain, class);
                let army = modifier * modified_share * cell_mod * state_modifier(class, state_type);
                let total = round_to(army * alert * 1000.0, 0).max(0.0);
                if total < 1.0 {
                    continue;
                }

                regiments.push(Regiment {
                    index,
                    state_id: si_i32,
                    cell: cell as u32,
                    unit_type: (*name).to_string(),
                    troops: total as u32,
                    attack: total * attack_factor(name, rng),
                    defense: total * attack_factor(name, rng) * 0.9,
                });
                index += 1;
            }
        }
    }

    pack.military = regiments;
    log::info!(
        "regiments generated: {}",
        pack.military.len().saturating_sub(1)
    );
}

/// Class-based strength factor (JS unit `a` values vary per unit).
fn attack_factor(name: &str, rng: &mut StdRng) -> f64 {
    let base = match name {
        "Knights" | "Cataphracts" => 4.0,
        "Cavalry" => 3.0,
        "Artillery" => 5.0,
        "Archers" => 2.0,
        _ => 1.5,
    };
    base * (0.95 + rng.random::<f64>() * 0.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_buckets_match_js_biomes() {
        let mut pack = Pack::new();
        pack.cells.heights = vec![80, 30, 20];
        pack.cells.biome_ids = vec![6, 8, 5];
        assert_eq!(terrain_of(&pack, 0), "highland");
        assert_eq!(terrain_of(&pack, 1), "wetland");
        assert_eq!(terrain_of(&pack, 2), "generic");
    }

    #[test]
    fn mounted_excels_on_steppe() {
        assert_eq!(cell_modifier("nomadic", "mounted"), 3.0);
    }
}
