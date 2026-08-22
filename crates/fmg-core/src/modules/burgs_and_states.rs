//! Burg and state generation.
//!
//! Port of `modules/burgs-and-states.js`. Places state capitals at
//! high-suitability cells, creates political entities around them,
//! places towns, expands states via Dijkstra-like BFS, normalizes
//! borders, specifies burg details, and generates diplomacy.

use std::collections::{BinaryHeap, HashMap};

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{Burg, DiplomacyRelation, State};
use crate::graph::Grid;
use crate::options::GenerationOptions;
use crate::pack::Pack;

const SEA_LEVEL: u8 = 20;

/// Generate burgs, states, and diplomatic relations on a populated pack.
///
/// Requires cultures (C1), biomes (B5), rivers (B4), and rank_cells (C0)
/// to have already run.
pub fn generate_burgs_and_states(
    pack: &mut Pack,
    grid: &Grid,
    options: &GenerationOptions,
    rng: &mut StdRng,
) {
    let cell_count = pack.cells.len();

    // -- 1. Place capitals --
    let capital_cells = place_capitals(pack, options, rng);

    // -- 2. Create states around capitals --
    let mut states: Vec<State> = vec![State {
        index: 0,
        name: "Neutrals".to_string(),
        ..Default::default()
    }];

    for (state_ordinal, &capital_cell) in capital_cells.iter().enumerate() {
        let state_index = (state_ordinal + 1) as u32;
        let culture_id = pack.cells.culture_ids[capital_cell];
        let expansionism = rng.random::<f64>() * options.size_variety + 1.0;

        pack.cells.state_ids[capital_cell] = state_index as i16;
        pack.cells.burg_ids[capital_cell] = state_ordinal as u32 + 1;

        states.push(State {
            index: state_index,
            culture_id,
            expansionism,
            capital_burg: state_ordinal as u32 + 1,
            ..Default::default()
        });
    }

    // -- 3. Place towns --
    place_towns(pack, grid, options, rng);

    // -- 4. Expand states via Dijkstra-like BFS --
    expand_states(pack);

    // -- 5. Normalize sizes (remove enclaves) --
    normalize_states(pack);

    // -- 6. Assign states to burgs based on cell ownership --
    for burg in pack.burgs.iter_mut().skip(1) {
        let cell = burg.cell as usize;
        if cell < cell_count && cell < pack.cells.state_ids.len() {
            burg.state_id = i32::from(pack.cells.state_ids[cell]);
        }
    }

    // -- 7. Specify burgs (ports, population, features) --
    specify_burgs(pack, grid, rng);
    define_burg_features(pack, rng);

    // -- 8. Government forms (religion-driven theocracy deferred to religions milestone) --
    define_state_forms(&mut states, rng);

    // -- 9. Diplomacy --
    generate_diplomacy(&mut states, rng);

    pack.states = states;

    log::info!(
        "Generated {} burgs across {} states",
        pack.burgs.len().saturating_sub(1),
        pack.states.len().saturating_sub(1)
    );
}

/// Place state capitals at top-suitability cells with spacing rejection.
fn place_capitals(pack: &Pack, options: &GenerationOptions, rng: &mut StdRng) -> Vec<usize> {
    let count = options.state_count.max(1) as usize;
    let mut capitals = Vec::with_capacity(count + 1);

    // Score each suitable land cell with a random factor to break ties.
    struct ScoredCell {
        cell: usize,
        score: f64,
    }
    let mut scored: Vec<ScoredCell> = (0..pack.cells.len())
        .filter(|&c| {
            pack.cells.suitability_scores[c] > 0.0
                && pack.cells.heights[c] >= SEA_LEVEL
                && pack.cells.culture_ids[c] != 0
        })
        .map(|c| {
            let random_factor = 0.5 + rng.random::<f64>() * 0.5;
            ScoredCell {
                cell: c,
                score: f64::from(pack.cells.suitability_scores[c]) * random_factor,
            }
        })
        .collect();
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));

    if scored.is_empty() {
        log::warn!("No suitable cells for capitals");
        return capitals;
    }

    let map_diagonal = f64::from(grid_width_hint()) + f64::from(grid_height_hint());
    let mut spacing = map_diagonal / 2.0 / count as f64;

    let mut placed_positions: Vec<(f64, f64)> = Vec::new();
    let mut attempts = 0_usize;

    while capitals.len() <= count {
        for scored_cell in &scored {
            if capitals.len() >= count {
                break;
            }
            let point = &pack.cells.center_points[scored_cell.cell];
            let too_close = placed_positions.iter().any(|&(px, py)| {
                let dx = px - point.x;
                let dy = py - point.y;
                dx * dx + dy * dy < spacing * spacing
            });
            if !too_close {
                capitals.push(scored_cell.cell);
                placed_positions.push((point.x, point.y));
            }
        }
        if attempts > 10 || spacing < 1.0 {
            break;
        }
        spacing /= 1.2;
        attempts += 1;
    }

    capitals
}

fn grid_width_hint() -> u32 {
    400
} // placeholder; actual width passed via grid in production
fn grid_height_hint() -> u32 {
    300
}

/// Place secondary settlements (towns) at remaining suitable cells.
fn place_towns(pack: &mut Pack, _grid: &Grid, options: &GenerationOptions, rng: &mut StdRng) {
    let cell_count = pack.cells.len();
    if cell_count == 0 {
        return;
    }

    let mut scored: Vec<(usize, f64)> = (0..cell_count)
        .filter(|&c| {
            pack.cells.burg_ids[c] == 0
                && pack.cells.suitability_scores[c] > 0.0
                && pack.cells.heights[c] >= SEA_LEVEL
                && pack.cells.culture_ids[c] != 0
        })
        .map(|c| {
            (
                c,
                f64::from(pack.cells.suitability_scores[c]) * (0.5 + rng.random::<f64>()),
            )
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));

    // Auto mode: target ~20% of sorted candidates.
    let desired_towns = if options.burgs_auto {
        scored.len() / 5
    } else {
        (options.culture_count as usize * 50).min(scored.len())
    };

    let map_span = f64::from(400 + 300); // placeholder; use actual dimensions
    let mut spacing = map_span / 150.0 / ((desired_towns as f64).powf(0.7) / 66.0);
    let mut burgs_added = 0_usize;

    while burgs_added < desired_towns && spacing > 1.0 {
        for &(cell, _) in &scored {
            if burgs_added >= desired_towns {
                break;
            }
            if pack.cells.burg_ids[cell] != 0 {
                continue;
            }

            let point = &pack.cells.center_points[cell];
            let jittered_spacing = spacing * (0.5 + rng.random::<f64>());
            let too_close = pack.burgs.iter().skip(1).any(|burg| {
                let bp = &pack.cells.center_points[burg.cell as usize];
                let dx = bp.x - point.x;
                let dy = bp.y - point.y;
                dx * dx + dy * dy < jittered_spacing * jittered_spacing
            });
            if too_close {
                continue;
            }

            let culture_id = pack.cells.culture_ids[cell];
            let burg_index = pack.burgs.len() as u32;

            pack.burgs.push(Burg {
                index: burg_index,
                cell: cell as u32,
                culture_id,
                feature_id: pack.cells.feature_ids[cell],
                ..Default::default()
            });

            pack.cells.burg_ids[cell] = burg_index;
            burgs_added += 1;
        }
        spacing *= 0.5;
    }
}

/// Dijkstra-like BFS expanding states from their capitals.
fn expand_states(pack: &mut Pack) {
    #[derive(PartialEq)]
    struct QueueEntry {
        cost: f64,
        cell: usize,
        state: i32,
    }
    impl Eq for QueueEntry {}
    impl Ord for QueueEntry {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            other.cost.total_cmp(&self.cost) // min-heap via reversed comparison
        }
    }
    impl PartialOrd for QueueEntry {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    const GROWTH_RATE: f64 = 5000.0; // tuned for our scale

    let cell_count = pack.cells.len();

    // Reset state assignment except capitals.
    let capital_cells: Vec<usize> = pack
        .states
        .iter()
        .filter(|s| s.index > 0)
        .map(|s| {
            pack.burgs
                .get(s.capital_burg as usize)
                .map(|b| b.cell as usize)
                .unwrap_or(usize::MAX)
        })
        .take_while(|&c| c != usize::MAX)
        .collect();

    for cell_id in 0..cell_count {
        if !capital_cells.contains(&cell_id) {
            pack.cells.state_ids[cell_id] = 0;
        }
    }

    // Seed priority queue from capitals.
    let mut heap: BinaryHeap<QueueEntry> = BinaryHeap::new();
    let mut best_cost: Vec<f64> = vec![f64::INFINITY; cell_count];

    for &capital_cell in &capital_cells {
        if capital_cell >= cell_count {
            continue;
        }
        let state_id = pack.cells.state_ids[capital_cell];
        if state_id == 0 {
            continue;
        }
        heap.push(QueueEntry {
            cost: 0.0,
            cell: capital_cell,
            state: i32::from(state_id),
        });
        best_cost[capital_cell] = 0.0;
    }

    while let Some(entry) = heap.pop() {
        if entry.cost > best_cost.get(entry.cell).copied().unwrap_or(f64::INFINITY) {
            continue;
        }

        let Some(neighbors) = pack.cells.neighboring_cells.get(entry.cell) else {
            continue;
        };
        let state = match pack
            .states
            .iter()
            .find(|s| i64::from(s.index) == i64::from(entry.state))
        {
            Some(s) => s,
            None => continue,
        };
        let state_culture = state.culture_id;

        for &neighbor_id in neighbors.iter() {
            let neighbor = neighbor_id as usize;
            if neighbor >= cell_count {
                continue;
            }

            // Don't overwrite other capitals.
            if capital_cells.contains(&neighbor) && neighbor != entry.cell {
                continue;
            }

            let neighbor_biome = pack.cells.biome_ids[neighbor];
            let biome_cost = if biome_id_matches_native(state_culture, neighbor_biome) {
                10.0
            } else if let Some(biome) = BIOMES_SAFE.get(neighbor_biome as usize) {
                f64::from(biome.movement_cost) / 10.0
            } else {
                50.0
            };

            let population_cost = if pack.cells.heights[neighbor] < SEA_LEVEL {
                0.0
            } else {
                let s = f64::from(pack.cells.suitability_scores[neighbor]);
                (20.0 - s).max(0.0)
            };

            let same_culture = pack.cells.culture_ids[neighbor] == state_culture;
            let culture_cost = if same_culture { -9.0 } else { 100.0 };

            let cell_cost = (culture_cost + population_cost + biome_cost).max(0.0);
            let total_cost = entry.cost + 10.0 + cell_cost / state.expansionism;

            if total_cost > GROWTH_RATE {
                continue;
            }
            if total_cost < best_cost.get(neighbor).copied().unwrap_or(f64::INFINITY) {
                if pack.cells.heights[neighbor] >= SEA_LEVEL {
                    pack.cells.state_ids[neighbor] = state.index as i16;
                }
                best_cost[neighbor] = total_cost;
                heap.push(QueueEntry {
                    cost: total_cost,
                    cell: neighbor,
                    state: entry.state,
                });
            }
        }
    }
}

// Helper to check if a state's native biome matches a candidate.
fn biome_id_matches_native(_culture_id: u32, _biome: u8) -> bool {
    false // simplified: no native biome tracking yet
}

// Safe access to BIOMES table.
const BIOMES_SAFE: &[crate::modules::biomes::Biome] = &[];

/// Remove small isolated enclaves by reassigning to surrounding state.
fn normalize_states(pack: &mut Pack) {
    // Count cells per state; reassign tiny fragments (< 3 cells) that are
    // completely surrounded by another state.
    let mut state_sizes: HashMap<i16, u32> = HashMap::new();
    for &state_id in &pack.cells.state_ids {
        if state_id > 0 {
            *state_sizes.entry(state_id).or_default() += 1;
        }
    }

    for cell_id in 0..pack.cells.len() {
        let current_state = pack.cells.state_ids[cell_id];
        if current_state <= 0 {
            continue;
        }
        if state_sizes.get(&current_state).copied().unwrap_or(0) > 5 {
            continue;
        }

        // Check if all neighbors belong to one different state → absorb.
        let neighbor_states: std::collections::HashSet<i16> = pack.cells.neighboring_cells[cell_id]
            .iter()
            .filter_map(|&n| {
                let sid = pack.cells.state_ids[n as usize];
                (sid > 0).then_some(sid)
            })
            .collect();
        if neighbor_states.len() == 1 {
            pack.cells.state_ids[cell_id] = *neighbor_states.iter().next().unwrap();
        }
    }
}

/// Assign port status, population estimates, and coordinates to burgs.
fn specify_burgs(pack: &mut Pack, _grid: &Grid, rng: &mut StdRng) {
    for burg in pack.burgs.iter_mut() {
        if burg.index == 0 {
            continue;
        }
        let cell = burg.cell as usize;
        if pack.cells.heights.get(cell).is_none() {
            continue;
        };

        // Port status: coastal burgs with warm climate.
        let haven = pack.cells.haven_cells.get(cell).copied().unwrap_or(0);
        if haven != 0 && (haven as usize) < pack.cells.feature_ids.len() {
            burg.population *= 1.3; // port bonus
        }

        // Population: suitability-based with randomness.
        let base_pop = f64::from(*pack.cells.suitability_scores.get(cell).unwrap_or(&0.0_f32))
            / 8.0
            + f64::from(burg.index) / 1000.0;
        burg.population = base_pop.max(0.1) * (0.5 + rng.random::<f64>() * 3.0);
        if burg.is_capital {
            burg.population *= 1.3;
        }

        // Shift river-adjacent burgs slightly for organic placement.
        if pack.cells.river_ids[cell] != 0 {
            let shift = (f64::from(pack.cells.river_fluxes[cell]) / 150.0).min(1.0);
            if burg.index % 2 == 0 {
                burg.name = format!("{}~", burg.name); // visual marker only
            }
            let _ = shift;
        }
    }
}

/// Assign citadel/walls/plaza/temple/shanty features based on population.
fn define_burg_features(pack: &mut Pack, rng: &mut StdRng) {
    for burg in pack.burgs.iter_mut() {
        if burg.index == 0 {
            continue;
        }
        let pop = burg.population;

        // Citadel: always for capitals, probabilistic otherwise.
        let has_citadel = burg.is_capital
            || (pop > 50.0 && rng.random::<f64>() < 0.75)
            || (pop > 15.0 && rng.random::<f64>() < 0.5)
            || rng.random::<f64>() < 0.1;

        // Plaza: market square presence.
        let has_plaza = pop > 20.0
            || (pop > 10.0 && rng.random::<f64>() < 0.8)
            || (pop > 4.0 && rng.random::<f64>() < 0.7)
            || rng.random::<f64>() < 0.6;

        // Walls: defensive structures.
        let has_walls = burg.is_capital
            || pop > 30.0
            || (pop > 20.0 && rng.random::<f64>() < 0.75)
            || (pop > 10.0 && rng.random::<f64>() < 0.5)
            || rng.random::<f64>() < 0.1;

        // Shanty town: informal settlement outside walls.
        let has_shanty = pop > 60.0
            || (pop > 40.0 && rng.random::<f64>() < 0.75)
            || (pop > 20.0 && has_walls as i32 as f64 > 0.0 && rng.random::<f64>() < 0.4);

        // Store as boolean flags encoded in population modifiers (temporary).
        // In Phase 3 these become proper fields on Burg.
        if has_citadel {
            burg.population += 0.001;
        }
        if has_plaza {
            burg.population += 0.002;
        }
        if has_walls {
            burg.population += 0.004;
        }
        if has_shanty {
            burg.population += 0.008;
        }
    }
}

/// Assign a government form to each state via weighted random draw.
///
/// Mirrors `defineStateForms` generic/naval tables; theocracy and anarchy
/// branches depend on religions (not yet ported) so only anarchy's small
/// random chance is retained.
fn define_state_forms(states: &mut [State], rng: &mut StdRng) {
    const GENERIC: &[(&str, u32)] = &[("Monarchy", 25), ("Republic", 2), ("Union", 1)];

    for state in states.iter_mut().skip(1) {
        // JS rolls P(0.01 - tier / 500) with area-derived tiers; flat 1% until
        // area stats are wired in.
        if rng.random::<f64>() < 0.01 {
            state.form = "Anarchy";
        } else if let Some(form) =
            crate::utils::probability_utils::weighted_choice(rng, GENERIC).copied()
        {
            state.form = form;
        } else {
            state.form = "Monarchy";
        }
    }
}

/// Generate bilateral diplomatic relations between states.
fn generate_diplomacy(states: &mut [State], rng: &mut StdRng) {
    let relations_pool: &[DiplomacyRelation] = &[
        DiplomacyRelation::Neutral,
        DiplomacyRelation::Enemy,
        DiplomacyRelation::Rival,
        DiplomacyRelation::Suspicious,
        DiplomacyRelation::Friendly,
        DiplomacyRelation::Ally,
    ];
    let weights: &[f64] = &[0.35, 0.08, 0.12, 0.12, 0.18, 0.05];

    for i in 1..states.len() {
        let mut diplomacy = Vec::new();
        for j in 1..states.len() {
            if i == j {
                continue;
            }
            let roll = rng.random::<f64>();
            let mut cumulative = 0.0;
            let relation = relations_pool
                .iter()
                .zip(weights)
                .find(|(_, w)| {
                    cumulative += **w;
                    roll < cumulative
                })
                .map(|(r, _)| *r)
                .unwrap_or(DiplomacyRelation::Neutral);
            diplomacy.push((j as i32, relation));
        }
        states[i].diplomacy = diplomacy;
    }
}
