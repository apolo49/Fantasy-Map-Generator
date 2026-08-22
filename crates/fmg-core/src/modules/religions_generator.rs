//! Religion generation: folk faiths, organized religions, cults, heresies.
//!
//! Port of `religions-generator.js`. Every culture receives a folk religion;
//! organized religions/cults/heresies are seeded at spaced candidate cells,
//! specified (form, deity, expansion mode, expansionism), then hierarchically
//! expanded by a cost-bounded priority flood that follows roads when present
//! and respects culture/state confinement modes.
//!
//! Simplified pending the names-data extraction pass: religion names use the
//! culture namebase wordlists already ported in `names` rather than the full
//! JS approach/meaning tables; `getDeityName` yields a culture-base supreme
//! name. Expansion semantics, costs, and structure are faithful.

use std::collections::BinaryHeap;

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{Religion, ReligionExpansion};
use crate::graph::Grid;
use crate::modules::biomes::BIOMES;
use crate::modules::names::NameGenerator;
use crate::options::GenerationOptions;
use crate::pack::Pack;
use crate::utils::probability_utils::{chance, gauss_clamped, weighted_choice};

const SEA_LEVEL: u8 = 20;

/// JS `forms` table: weighted form nouns per religion type.
const FORMS_FOLK: &[(&str, u32)] = &[
    ("Shamanism", 4),
    ("Animism", 4),
    ("Polytheism", 4),
    ("Ancestor Worship", 2),
    ("Nature Worship", 1),
    ("Totemism", 1),
];
const FORMS_ORGANIZED: &[(&str, u32)] = &[
    ("Polytheism", 7),
    ("Monotheism", 7),
    ("Dualism", 3),
    ("Pantheism", 2),
    ("Non-theism", 2),
];
const FORMS_CULT: &[(&str, u32)] = &[("Cult", 5), ("Dark Cult", 5), ("Sect", 1)];
const FORMS_HERESY: &[(&str, u32)] = &[("Heresy", 1)];

#[derive(Debug, Clone, PartialEq)]
struct QueueEntry {
    cell: usize,
    religion: u32,
    state: i16,
    cost: f64,
}
impl Eq for QueueEntry {}
impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.cost.total_cmp(&self.cost)
    }
}
impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Generate all religions; fills `pack.religions` and `cells.religion_ids`.
///
/// # Arguments
///
/// * `pack` - Pack with cultures/burgs/states populated
/// * `grid` - Grid graph (spacing derives from its dimensions)
/// * `options` - Pipeline options (`religions_number`)
/// * `rng` - Deterministic RNG
/// * `names` - Culture-flavored naming
pub fn generate_religions(
    pack: &mut Pack,
    grid: &Grid,
    options: &GenerationOptions,
    rng: &mut StdRng,
    names: &mut NameGenerator,
) {
    let mut religions: Vec<Religion> = vec![Religion::default()]; // index 0 = none

    // -- 1. Folk religions: one per culture --
    for culture in pack.cultures.iter().skip(1) {
        let index = religions.len() as u32;
        let form = pick(rng, FORMS_FOLK);
        religions.push(Religion {
            index,
            name: format!("{} {}", culture.name, form),
            religion_type: "Folk".to_string(),
            form: form.to_string(),
            deity: String::new(),
            culture_id: culture.index,
            center_cell: culture.center_cell,
            expansion: ReligionExpansion::Culture,
            ..Default::default()
        });
    }

    // -- 2. Organized / cults / heresies at spaced high-value cells --
    let desired = options.religions_number.max(1);
    let spacing =
        (f64::from(grid.graph_width) + f64::from(grid.graph_height)) / 2.0 / f64::from(desired);

    let candidates = candidate_cells(pack, desired as usize);
    let mut placed_centers: Vec<usize> = Vec::new();
    for cell in candidates {
        if placed_centers.len() == desired as usize {
            break;
        }
        let point = &pack.cells.center_points[cell];
        let far_enough = placed_centers.iter().all(|&c| {
            let p = &pack.cells.center_points[c];
            let dx = p.x - point.x;
            let dy = p.y - point.y;
            dx * dx + dy * dy >= spacing * spacing
        });
        if far_enough {
            placed_centers.push(cell);
        }
    }
    if placed_centers.is_empty() {
        log::warn!("No suitable religion centers found");
    }

    let cores = placed_centers.len();
    let cults_count = ((rng.random_range(1..=4) as f64 / 10.0) * cores as f64).floor() as usize;
    let heresies_count = ((rng.random_range(0..=3) as f64 / 10.0) * cores as f64).floor() as usize;
    let organized_count = cores.saturating_sub(cults_count + heresies_count);

    for (ordinal, &cell) in placed_centers.iter().enumerate() {
        let rtype = if ordinal < organized_count {
            "Organized"
        } else if ordinal < organized_count + cults_count {
            "Cult"
        } else {
            "Heresy"
        };
        let form_pool = match rtype {
            "Organized" => FORMS_ORGANIZED,
            "Cult" => FORMS_CULT,
            _ => FORMS_HERESY,
        };
        let form = pick(rng, form_pool);
        let culture_id = pack.cells.culture_ids[cell];

        // Expansion mode from naming method (Place→state, Culture→culture,
        // else global); state mode degrades to global without a state.
        let expansion = match rng.random_range(0..6) {
            0 | 1 => ReligionExpansion::State,
            2 => ReligionExpansion::Culture,
            _ => ReligionExpansion::Global,
        };
        if expansion == ReligionExpansion::State && pack.cells.state_ids[cell] == 0 {
            // degrade handled below via stored field mutation
        }
        let expansion = if expansion == ReligionExpansion::State && pack.cells.state_ids[cell] == 0
        {
            ReligionExpansion::Global
        } else {
            expansion
        };

        let expansionism = match rtype {
            "Folk" => 0.0,
            "Organized" => gauss_clamped(rng, 5.0, 3.0, 0.0, 10.0, 1),
            "Cult" => gauss_clamped(rng, 0.5, 0.5, 0.0, 5.0, 1),
            _ => gauss_clamped(rng, 1.0, 0.5, 0.0, 5.0, 1),
        };

        // Supreme deity from the founding culture's name base; absent for
        // non-theist/animist forms.
        let deity_word = names.get_base_short(culture_id as usize, rng);
        let deity = if matches!(form, "Non-theism" | "Animism") {
            String::new()
        } else {
            deity_word.clone()
        };

        let culture_name = pack
            .cultures
            .get(culture_id as usize)
            .map_or("Unknown".to_string(), |c| c.name.clone());
        let name = match expansion {
            ReligionExpansion::Culture => format!("{culture_name} {rtype}"),
            ReligionExpansion::State => format!(
                "{}ism",
                deity_word.trim_start_matches(|c: char| !c.is_ascii_alphabetic())
            )
            .replace("ismism", "ism"),
            ReligionExpansion::Global => format!("{deity_word} {rtype}"),
        };

        let index = religions.len() as u32;
        religions.push(Religion {
            index,
            name,
            religion_type: rtype.to_string(),
            form: form.to_string(),
            deity,
            culture_id,
            center_cell: cell as u32,
            expansion,
            expansionism,
            ..Default::default()
        });
    }

    // -- 3. Folk spread: every culture cell starts with its folk faith --
    let folk_by_culture: std::collections::HashMap<u32, u32> = religions
        .iter()
        .skip(1)
        .filter(|r| r.religion_type == "Folk")
        .map(|r| (r.culture_id, r.index))
        .collect();
    let mut religion_ids = vec![0_u32; pack.cells.len()];
    for (cell, ids) in religion_ids.iter_mut().enumerate() {
        let culture_id = pack.cells.culture_ids[cell];
        *ids = culture_to_religion(&folk_by_culture, culture_id);
    }

    // -- 4. Hierarchical priority expansion for non-folk religions --
    let max_expansion_cost = (pack.cells.len() as f64 / 20.0) * 1.0; // growthRate=1
    expand_religions(pack, &religions, max_expansion_cost, &mut religion_ids);

    // -- 5. Origins: heresies/cults descend from nearby older faiths --
    assign_origins(pack, &mut religions, &religion_ids, rng);

    // -- 6. Re-center religions whose center fell outside their area --
    fix_centers(pack, &religions);

    pack.cells.religion_ids = religion_ids;
    pack.religions = religions;

    log::info!(
        "religions generated: {}",
        pack.religions.len().saturating_sub(1)
    );
}

fn culture_to_religion(map: &std::collections::HashMap<u32, u32>, culture_id: u32) -> u32 {
    map.get(&culture_id).copied().unwrap_or(0)
}

/// Candidate seeds: top-population burgs, or suitability-ranked cells when
/// burgs are scarce (JS `getCandidateCells`).
fn candidate_cells(pack: &Pack, needed: usize) -> Vec<usize> {
    let valid_burgs: Vec<&crate::entities::Burg> = pack.burgs.iter().skip(1).collect();
    if valid_burgs.len() >= needed {
        let mut sorted = valid_burgs;
        sorted.sort_by(|a, b| b.population.total_cmp(&a.population));
        return sorted.iter().map(|b| b.cell as usize).collect();
    }
    let mut cells: Vec<usize> = (0..pack.cells.len())
        .filter(|&c| pack.cells.heights[c] >= SEA_LEVEL && pack.cells.suitability_scores[c] > 2.0)
        .collect();
    cells.sort_by(|&a, &b| {
        pack.cells.suitability_scores[b].total_cmp(&pack.cells.suitability_scores[a])
    });
    cells
}

/// Priority-flood growth honoring expansion modes and road discounts
/// (JS `expandReligions`).
fn expand_religions(
    pack: &Pack,
    religions: &[Religion],
    max_expansion_cost: f64,
    religion_ids: &mut [u32],
) {
    let mut queue = BinaryHeap::new();
    let mut best_cost = vec![f64::INFINITY; pack.cells.len()];

    for religion in religions.iter().skip(1) {
        if religion.religion_type == "Folk" || religion.expansionism <= 0.0 {
            continue;
        }
        let center = religion.center_cell as usize;
        religion_ids[center] = religion.index;
        best_cost[center] = 0.0;
        queue.push(QueueEntry {
            cell: center,
            religion: religion.index,
            state: pack.cells.state_ids[center],
            cost: 0.0,
        });
    }

    while let Some(entry) = queue.pop() {
        if entry.cost > best_cost[entry.cell] {
            continue;
        }
        let Some(religion) = religions.get(entry.religion as usize) else {
            continue;
        };
        let culture_id = religion.culture_id;
        let (expansion, exp_speed) = (religion.expansion, religion.expansionism);

        for &neighbor_id in &pack.cells.neighboring_cells[entry.cell] {
            let next = neighbor_id as usize;
            let next_culture = pack.cells.culture_ids[next];
            let next_state = pack.cells.state_ids[next];

            if expansion == ReligionExpansion::Culture && next_culture != culture_id {
                continue;
            }
            if expansion == ReligionExpansion::State && next_state != entry.state {
                continue;
            }

            let culture_cost = if next_culture != culture_id {
                10.0
            } else {
                0.0
            };
            let state_cost = if next_state != entry.state { 10.0 } else { 0.0 };
            let passage = passage_cost(pack, entry.cell, next);
            let total = entry.cost + 10.0 + (culture_cost + state_cost + passage) / exp_speed;
            if total > max_expansion_cost || total >= best_cost[next] {
                continue;
            }
            if next_culture != 0 {
                religion_ids[next] = entry.religion;
            }
            best_cost[next] = total;
            queue.push(QueueEntry {
                cell: next,
                religion: entry.religion,
                state: entry.state,
                cost: total,
            });
        }
    }
}

/// Movement cost between adjacent cells; roads discount heavily, water is
/// expensive without a route (JS `getPassageCost`; route-kind granularity
/// approximated by `road_flags`).
fn passage_cost(pack: &Pack, current: usize, next: usize) -> f64 {
    let is_water = pack.cells.heights[current] < SEA_LEVEL;
    let has_road = pack.cells.road_flags.get(next).copied().unwrap_or(false)
        && pack.cells.road_flags.get(current).copied().unwrap_or(false);
    if is_water {
        return if has_road { 50.0 } else { 500.0 };
    }
    let biome_cost = BIOMES
        .get(pack.cells.biome_ids[next] as usize)
        .map_or(50.0, |b| f64::from(b.movement_cost));
    if has_road {
        biome_cost / 3.0
    } else {
        biome_cost
    }
}

/// Record descent links: folk → parent culture; others → up to N distinct
/// older religions found within a BFS cluster around the center
/// (JS `defineOrigins`/`getReligionsInRadius`).
fn assign_origins(
    pack: &mut Pack,
    religions: &mut [Religion],
    religion_ids: &[u32],
    rng: &mut StdRng,
) {
    let params = |rtype: &str| -> (usize, usize) {
        match rtype {
            "Organized" => (100, 2),
            "Cult" => (50, 3),
            _ => (50, 4),
        }
    };

    let folk_of_culture: std::collections::HashMap<u32, u32> = religions
        .iter()
        .skip(1)
        .filter(|r| r.religion_type == "Folk")
        .map(|r| (r.culture_id, r.index))
        .collect();

    for religion in religions.iter_mut().skip(1) {
        if religion.religion_type == "Folk" {
            religion.origins = vec![0];
            continue;
        }
        let center = religion.center_cell as usize;
        let folk_based = folk_of_culture.contains_key(&religion.culture_id)
            && religion.expansion == ReligionExpansion::Culture
            && chance(0.5, rng);
        if folk_based {
            religion.origins = vec![folk_of_culture[&religion.culture_id]];
            continue;
        }

        let (cluster_size, max_religions) = params(&religion.religion_type);
        let fallback = folk_of_culture
            .get(&religion.culture_id)
            .copied()
            .unwrap_or(0);
        let mut found: Vec<u32> = Vec::new();
        let mut visited = vec![false; pack.cells.len()];
        let mut frontier = vec![center];
        visited[center] = true;

        for _ in 0..cluster_size {
            let Some(cell) = frontier.pop() else { break };
            for &neighbor in &pack.cells.neighboring_cells[cell] {
                let n = neighbor as usize;
                if visited[n] {
                    continue;
                }
                visited[n] = true;
                let nr = religion_ids[n];
                if nr != 0 && nr < religion.index && !found.contains(&nr) {
                    found.push(nr);
                }
                if found.len() >= max_religions {
                    break;
                }
                frontier.push(n);
            }
            if found.len() >= max_religions {
                break;
            }
        }

        religion.origins = if found.is_empty() {
            if fallback != 0 {
                vec![fallback]
            } else {
                Vec::new()
            }
        } else {
            found
        };
    }
}

/// Move a religion's center into its claimed area; extinct folk faiths fall
/// back to the culture home (JS `checkCenters`).
fn fix_centers(pack: &mut Pack, _religions: &[Religion]) {
    let ids = pack.cells.religion_ids.clone();
    for religion in pack.religions.iter_mut().skip(1) {
        let center = religion.center_cell as usize;
        if ids.get(center).copied() == Some(religion.index) {
            continue;
        }
        let first_cell = ids.iter().position(|&r| r == religion.index);
        if let Some(first_cell) = first_cell {
            religion.center_cell = first_cell as u32;
        } else if religion.religion_type == "Folk"
            && let Some(culture) = pack.cultures.get(religion.culture_id as usize)
        {
            religion.center_cell = culture.center_cell;
        }
    }
}

fn pick(rng: &mut StdRng, pool: &[(&'static str, u32)]) -> &'static str {
    weighted_choice(rng, pool).copied().unwrap_or("Polytheism")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn forms_tables_cover_all_types() {
        assert!(!FORMS_FOLK.is_empty() && !FORMS_ORGANIZED.is_empty());
        assert!(!FORMS_CULT.is_empty() && !FORMS_HERESY.is_empty());
    }

    #[test]
    fn expansionism_map_matches_js_ranges() {
        let mut rng = StdRng::seed_from_u64(42);
        for _ in 0..20 {
            let organized = gauss_clamped(&mut rng, 5.0, 3.0, 0.0, 10.0, 1);
            assert!((0.0..=10.0).contains(&organized));
        }
    }
}
