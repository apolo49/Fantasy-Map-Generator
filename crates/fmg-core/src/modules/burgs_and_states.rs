//! Burg and state generation.
//!
//! Port of `modules/burgs-and-states.js`. Places state capitals at
//! high-suitability cells, creates political entities around them,
//! places towns, expands states via Dijkstra-like BFS, normalizes
//! borders, specifies burg details, and generates diplomacy.

use std::collections::{BinaryHeap, HashMap};

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{Burg, Campaign, CultureType, DiplomacyRelation, State};
use crate::graph::Grid;
use crate::modules::features::FeatureKind;
use crate::options::GenerationOptions;
use crate::pack::Pack;
use crate::utils::probability_utils::{chance, gauss_clamped, weighted_choice};
use crate::utils::string_utils::{get_adjective, trim_vowels};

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
    current_year: u32,
    names: &mut crate::modules::names::NameGenerator,
) {
    let cell_count = pack.cells.len();
    if pack.burgs.is_empty() {
        pack.burgs.push(Burg::default()); // index 0 sentinel
    }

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
        // JS: state type is the founding culture's type ("Naval" etc.)
        let state_type = pack
            .cultures
            .get(culture_id as usize)
            .map_or(CultureType::Generic, |c| c.culture_type);

        pack.cells.state_ids[capital_cell] = state_index as i16;
        pack.cells.burg_ids[capital_cell] = state_ordinal as u32 + 1;

        // Names (JS createStates): burg takes the culture short; the state
        // name builds on it (or directly on the burg for every fifth state).
        let culture_short = names.get_base_short(culture_id as usize, rng);
        let burg_name = culture_short.clone();
        let basename = if burg_name.chars().count() < 9 && chance(0.2, rng) {
            burg_name.clone()
        } else {
            culture_short
        };
        let state_name = names.get_state_name(&basename, culture_id as usize, rng);

        // Fresh state arms from the founding culture's type (JS createStates).
        let state_coa =
            crate::modules::coa::generate_coa(None, 0.0, 0.0, state_type.as_str(), None, rng);

        // Capital burg entity (JS createStates pushes one per state).
        let burg_index = state_ordinal as u32 + 1;
        pack.cells.burg_ids[capital_cell] = burg_index;
        pack.burgs.push(Burg {
            index: burg_index,
            cell: capital_cell as u32,
            name: burg_name,
            culture_id,
            state_id: state_index as i32,
            feature_id: pack.cells.feature_ids[capital_cell],
            is_capital: true,
            ..Default::default()
        });

        states.push(State {
            index: state_index,
            name: state_name,
            culture_id,
            expansionism,
            capital_burg: state_ordinal as u32 + 1,
            state_type,
            center_cell: capital_cell as u32,
            coa: Some(state_coa),
            ..Default::default()
        });
    }

    // -- 3. Place towns --
    place_towns(pack, grid, options, rng, names);

    // -- 4. Expand states via Dijkstra-like BFS --
    expand_states(pack, &capital_cells, &states);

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

    // -- 8. Diplomacy (relations matrix) --
    generate_diplomacy(&mut states, rng);

    pack.states = states;

    // -- 7b. Burg emblems (JS emblems inside specifyBurgs; run after state
    //        assignment so parent arms are reachable) --
    define_burg_coas(pack, rng);
    {
        let (cells, burgs) = (&pack.cells, &pack.burgs);
        collect_statistics(&mut pack.states, cells, burgs);
    }

    assign_state_colors(&mut pack.states);

    let mut campaign_names = crate::modules::names::NameGenerator::new();
    generate_campaigns(&mut pack.states, &mut campaign_names, rng, current_year);
    declare_wars(&mut pack.states, rng, current_year);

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

    let map_diagonal = map_span(pack);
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

/// Approximate `graphWidth + graphHeight` from the cell bounding box.
fn map_span(pack: &Pack) -> f64 {
    let Some(last) = pack.cells.center_points.last() else {
        return 0.0;
    };
    let mut max_x = 0.0_f64;
    let mut max_y = 0.0_f64;
    for point in &pack.cells.center_points {
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }
    let _ = last;
    max_x + max_y
}

/// Place secondary settlements (towns) at remaining suitable cells.
fn place_towns(
    pack: &mut Pack,
    _grid: &Grid,
    options: &GenerationOptions,
    rng: &mut StdRng,
    names: &mut crate::modules::names::NameGenerator,
) {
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

    let map_span = map_span(pack);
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
            let town_name = names.get_base_short(culture_id as usize, rng);

            pack.burgs.push(Burg {
                index: burg_index,
                cell: cell as u32,
                name: town_name,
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
fn expand_states(pack: &mut Pack, capital_cells: &[usize], states: &[State]) {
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
    for (cell_id, state_id) in pack.cells.state_ids.iter_mut().enumerate().take(cell_count) {
        if !capital_cells.contains(&cell_id) {
            *state_id = 0;
        }
    }

    // Seed priority queue from capitals.
    let mut heap: BinaryHeap<QueueEntry> = BinaryHeap::new();
    let mut best_cost: Vec<f64> = vec![f64::INFINITY; cell_count];

    for &capital_cell in capital_cells {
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
        let state = match states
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

/// Assign port status, population, and settlement class to every burg.
///
/// Faithful port of JS `specifyBurgs`: ports are coastline burgs on warm
/// water bodies (`temp > 0 °C`) that are either capitals with any harbor or
/// towns with a prime harbor (`water_neighbor_counts == 1`). Population
/// keeps urbanization near the JS 10% rate.
fn specify_burgs(pack: &mut Pack, grid: &Grid, rng: &mut StdRng) {
    let cell_count = pack.cells.len();
    for burg_index in 1..pack.burgs.len() {
        let cell = pack.burgs[burg_index].cell as usize;
        if cell >= cell_count {
            continue;
        }

        let haven = pack.cells.haven_cells[cell];
        let is_port_burg = if haven != 0 && (haven as usize) < cell_count {
            let g = pack.cells.grid_cell_indices[cell] as usize;
            let temp = crate::climate::annual_mean_temperature_celsius(&grid.climate, g);
            let water_body = pack.cells.feature_ids[haven as usize];
            let harbor_count = f64::from(pack.cells.water_neighbor_counts[cell]);
            let body_ok = pack
                .features
                .iter()
                .any(|f| f.index == water_body && f.cell_count > 1);
            temp > 0.0
                && body_ok
                && ((pack.burgs[burg_index].is_capital && harbor_count > 0.0)
                    || harbor_count == 1.0)
        } else {
            false
        };
        pack.burgs[burg_index].port = if is_port_burg {
            pack.cells.feature_ids[haven as usize]
        } else {
            0
        };

        // Population: suitability base plus small id/cell jitter terms.
        let s = f64::from(pack.cells.suitability_scores[cell]);
        let i = f64::from(burg_index as u32);
        let c = f64::from(cell as u32 % 100);
        let mut population = (s / 8.0 + i / 1000.0 + c / 1000.0).max(0.1);
        if pack.burgs[burg_index].is_capital {
            population *= 1.3;
        }
        if is_port_burg {
            population *= 1.3;
        }
        population *= gauss_clamped(rng, 2.0, 3.0, 0.6, 20.0, 3);
        pack.burgs[burg_index].population = crate::utils::number_utils::round_to(population, 3);

        pack.burgs[burg_index].burg_type = get_burg_type(pack, cell, pack.burgs[burg_index].port);
    }

    // De-assign port status when a feature would have exactly one port (JS).
    for feature in pack.features.iter() {
        if feature.index == 0 || feature.is_land || feature.touches_map_edge {
            continue;
        }
        let ports_on_body: Vec<usize> = (1..pack.burgs.len())
            .filter(|&b| pack.burgs[b].port == feature.index)
            .collect();
        if ports_on_body.len() == 1 {
            pack.burgs[ports_on_body[0]].port = 0;
        }
    }
}

/// Settlement class from local terrain (JS `getType`).
fn get_burg_type(pack: &Pack, cell: usize, port: u32) -> String {
    if port != 0 {
        return "Naval".to_string();
    }

    let haven = pack.cells.haven_cells[cell];
    if haven != 0 && (haven as usize) < pack.cells.len() {
        let water_feature = pack.cells.feature_ids[haven as usize];
        if let Some(f) = pack.features.iter().find(|f| f.index == water_feature)
            && f.kind == FeatureKind::Lake
        {
            return "Lake".to_string();
        }
    }

    if pack.cells.heights[cell] > 60 {
        return "Highland".to_string();
    }

    if pack.cells.river_ids[cell] != 0 && f64::from(pack.cells.river_fluxes[cell]) >= 100.0 {
        return "River".to_string();
    }

    let biome = pack.cells.biome_ids[cell];
    let rural = f64::from(pack.cells.rural_population[cell]);
    if pack.cells.burg_ids[cell] == 0 || rural <= 5.0 {
        if rural < 5.0 && (1..=4).contains(&biome) {
            return "Nomadic".to_string();
        }
        if biome > 4 && biome < 10 {
            return "Hunting".to_string();
        }
    }

    "Generic".to_string()
}

/// Aggregate per-state area, population, burg counts, and neighbor sets
/// (JS `collectStatistics`). Neighbors include the neutral id `0`, matching
/// the JS set semantics. Must run after `pack.states` has been assigned.
pub fn collect_statistics(states: &mut [State], cells: &crate::pack::PackCells, burgs: &[Burg]) {
    for state in states.iter_mut() {
        state.area = 0.0;
        state.urban_population = 0.0;
        state.rural_population = 0.0;
        state.burgs_count = 0;
        state.neighbors.clear();
    }

    for cell in 0..cells.len() {
        if cells.heights[cell] < SEA_LEVEL {
            continue;
        }
        let state_id = i32::from(cells.state_ids[cell]);
        if state_id <= 0 || state_id as usize >= states.len() {
            continue;
        }
        let state = &mut states[state_id as usize];

        for &neighbor in &cells.neighboring_cells[cell] {
            let n_state = cells.state_ids[neighbor as usize];
            if cells.heights[neighbor as usize] >= SEA_LEVEL
                && n_state != cells.state_ids[cell]
                && !state
                    .neighbors
                    .contains(&(u32::try_from(n_state.max(0)).unwrap_or(0)))
            {
                state
                    .neighbors
                    .push(u32::try_from(n_state.max(0)).unwrap_or(0));
            }
        }

        state.cells_count += 1;
        state.area += f64::from(cells.polygon_areas[cell]);
        state.rural_population += f64::from(cells.rural_population[cell]);
        let burg_id = cells.burg_ids[cell];
        if burg_id != 0
            && let Some(burg) = burgs.get(burg_id as usize)
        {
            state.urban_population += burg.population;
            state.burgs_count += 1;
        }
    }
}

/// Assign citadel/walls/plaza/temple/shanty features based on population.
///
/// Runs after provinces in the pipeline (JS position) so state forms —
/// and therefore the theocracy temple bonus — are already resolved.
pub fn define_burg_features(pack: &mut Pack, rng: &mut StdRng) {
    for burg_index in 1..pack.burgs.len() {
        let burg = &mut pack.burgs[burg_index];
        let pop = burg.population;

        burg.citadel = burg.is_capital
            || (pop > 50.0 && chance(0.75, rng))
            || (pop > 15.0 && chance(0.5, rng))
            || chance(0.1, rng);

        burg.plaza = pop > 20.0
            || (pop > 10.0 && chance(0.8, rng))
            || (pop > 4.0 && chance(0.7, rng))
            || chance(0.6, rng);

        burg.walls = burg.is_capital
            || pop > 30.0
            || (pop > 20.0 && chance(0.75, rng))
            || (pop > 10.0 && chance(0.5, rng))
            || chance(0.1, rng);

        burg.shanty = pop > 60.0
            || (pop > 40.0 && chance(0.75, rng))
            || (pop > 20.0 && burg.walls && chance(0.4, rng));

        // Temple: guaranteed by size, boosted under theocratic states whose
        // center follows a state-expansion religion.
        let cell = burg.cell as usize;
        let religion_id = pack.cells.religion_ids[cell];
        let state_form = pack
            .states
            .get(burg.state_id.max(0) as usize)
            .map_or("", |s| s.form);
        let religion_boosted = religion_id != 0 && state_form == "Theocracy";
        burg.temple = (religion_boosted && chance(0.5, rng))
            || pop > 50.0
            || (pop > 35.0 && chance(0.75, rng))
            || (pop > 20.0 && chance(0.5, rng));
    }
}

/// Greedy palette assignment over the fixed 6-color scheme (JS
/// `assignColors`): first index unused by any neighbor; if all six are
/// taken, the index with the fewest neighbors claiming it. Deterministic
/// fallback replaces JS `getRandomColor()`.
fn assign_state_colors(states: &mut [State]) {
    const PALETTE_LEN: u8 = 6;
    for i in 1..states.len() {
        let mut used_by_neighbors = [0_u8; 6];
        for &neighbor in &states[i].neighbors {
            let n = usize::try_from(neighbor).unwrap_or(usize::MAX);
            if n < states.len() {
                used_by_neighbors[states[n].color_index as usize % 6] += 1;
            }
        }
        let chosen = (0..PALETTE_LEN)
            .min_by_key(|&idx| {
                (
                    used_by_neighbors[idx as usize],
                    idx, // deterministic tie-break: lowest index
                )
            })
            .unwrap_or(0);
        states[i].color_index = chosen;
    }
}
/// Assign each burg its coat of arms derived from the state arms with
/// kinship adjustments (JS emblem block of `specifyBurgs`).
fn define_burg_coas(pack: &mut Pack, rng: &mut StdRng) {
    for burg_index in 1..pack.burgs.len() {
        let burg = pack.burgs[burg_index].clone();
        if burg.state_id <= 0 || burg.state_id as usize >= pack.states.len() {
            continue;
        }
        let mut kinship = 0.25_f64;
        if burg.is_capital {
            kinship += 0.1;
        } else if burg.port != 0 {
            kinship -= 0.1;
        }
        let state_culture = pack.states[burg.state_id as usize].culture_id;
        if burg.culture_id != state_culture {
            kinship -= 0.25;
        }
        let coa_type = if burg.is_capital && chance(0.2, rng) {
            "Capital"
        } else if burg.burg_type == "Generic" {
            "City"
        } else {
            burg.burg_type.as_str()
        };
        let parent_arms = pack.states[burg.state_id as usize].coa.clone();
        let coa = crate::modules::coa::generate_coa(
            parent_arms.as_ref(),
            kinship,
            0.0,
            coa_type,
            None,
            rng,
        );
        pack.burgs[burg_index].coa = Some(coa);
    }
}
/// Assign government form, form noun, and full display title to each state.
///
/// Full port of JS `defineStateForms`: monarchy tiers from area statistics,
/// naval/generic splits by founding culture type, religion-driven theocracy,
/// rare anarchy. Adjective-based titles (`"Ravian Empire"` style) arrive with
/// the names-module adjective pass; titles currently use `"Form of Name"`.
pub fn define_state_forms(pack: &mut Pack, rng: &mut StdRng) {
    const GENERIC: &[(&str, u32)] = &[("Monarchy", 25), ("Republic", 2), ("Union", 1)];
    const NAVAL: &[(&str, u32)] = &[("Monarchy", 25), ("Republic", 8), ("Union", 3)];
    const MONARCHY_TIERS: [&str; 5] = ["Duchy", "Grand Duchy", "Principality", "Kingdom", "Empire"];
    const REPUBLIC_FORMS: &[(&str, u32)] = &[
        ("Republic", 75),
        ("Federation", 4),
        ("Trade Company", 4),
        ("Most Serene Republic", 2),
        ("Oligarchy", 2),
        ("Tetrarchy", 1),
        ("Triumvirate", 1),
        ("Diarchy", 1),
        ("Junta", 1),
    ];
    const UNION_FORMS: &[(&str, u32)] = &[
        ("Union", 3),
        ("League", 4),
        ("Confederation", 1),
        ("United Kingdom", 1),
        ("United Republic", 1),
        ("United Provinces", 2),
        ("Commonwealth", 1),
        ("Heptarchy", 1),
    ];
    const THEOCRACY_FORMS: &[(&str, u32)] = &[
        ("Theocracy", 20),
        ("Brotherhood", 1),
        ("Thearchy", 2),
        ("See", 1),
        ("Holy State", 1),
    ];
    const ANARCHY_FORMS: &[(&str, u32)] = &[
        ("Free Territory", 2),
        ("Council", 3),
        ("Commune", 1),
        ("Community", 1),
    ];

    let state_count = pack.states.len().saturating_sub(1);
    if state_count == 0 {
        return;
    }

    let mut areas: Vec<f64> = pack.states[1..].iter().map(|s| s.area).collect();
    let median_area = median_of(&mut areas);
    let mut descending: Vec<f64> = pack.states[1..].iter().map(|s| s.area).collect();
    descending.sort_by(|a, b| b.total_cmp(a));
    let empire_index = ((state_count as f64).powf(0.4).ceil() as usize)
        .saturating_sub(2)
        .min(descending.len() - 1);
    let empire_min = descending[empire_index];

    for state in pack.states.iter_mut().skip(1) {
        let tier = if median_area > 0.0 {
            let mut t = ((state.area / median_area) * 2.6).floor() as usize;
            if t > 4 {
                t = 4;
            }
            if t == 4 && state.area < empire_min {
                t = 3;
            }
            t
        } else {
            0
        };

        // Theocracy when the state religion spreads by state; also possible
        // for organized cults (pre-religions this branch never triggers).
        let center_religion = pack.cells.religion_ids[state.center_cell as usize];
        let is_theocracy =
            center_religion != 0 && (center_religion as usize) < pack.religions.len() && {
                let religion = &pack.religions[center_religion as usize];
                religion.expansion == crate::entities::ReligionExpansion::State
                    || (chance(0.1, rng)
                        && matches!(religion.religion_type.as_str(), "Organized" | "Cult"))
            };
        let is_anarchy = chance(0.01 - f64::from(tier as i32) / 500.0, rng);

        let is_naval = state.state_type == CultureType::Naval;
        state.form = if is_theocracy {
            "Theocracy"
        } else if is_anarchy {
            "Anarchy"
        } else if is_naval {
            weighted_choice(rng, NAVAL).copied().unwrap_or("Monarchy")
        } else {
            weighted_choice(rng, GENERIC).copied().unwrap_or("Monarchy")
        };

        state.form_name = match state.form {
            "Monarchy" => {
                let mut form_name = MONARCHY_TIERS[tier].to_string();
                let has_overlord = state
                    .diplomacy
                    .iter()
                    .any(|(_, r)| matches!(r, DiplomacyRelation::Tributary));
                if form_name == "Duchy"
                    && state.neighbors.len() > 1
                    && rng.random_range(0..6) < state.neighbors.len()
                    && has_overlord
                {
                    form_name = "Marches".to_string();
                } else if state.culture_id != 0 && has_overlord && chance(0.3, rng) {
                    // JS reserves this for English-base cultures (base === 1).
                    form_name = "Dominion".to_string();
                }
                form_name
            }
            "Republic" => pick_form(rng, REPUBLIC_FORMS),
            "Union" => pick_form(rng, UNION_FORMS),
            "Theocracy" => pick_form(rng, THEOCRACY_FORMS),
            _ => pick_form(rng, ANARCHY_FORMS),
        };

        state.full_name = get_full_name(&state.name, &state.form_name, rng);
    }
}

fn pick_form(rng: &mut StdRng, pool: &[(&str, u32)]) -> String {
    weighted_choice(rng, pool)
        .copied()
        .unwrap_or("Territory")
        .to_string()
}

/// Forms displayed with an adjective title, e.g. `"Ravian Empire"` (JS
/// `adjForms`).
const ADJ_FORMS: &[&str] = &[
    "Empire",
    "Sultanate",
    "Khaganate",
    "Shogunate",
    "Caliphate",
    "Despotate",
    "Theocracy",
    "Oligarchy",
    "Union",
    "Confederation",
    "Trade Company",
    "League",
    "Tetrarchy",
    "Triumvirate",
    "Diarchy",
    "Horde",
    "Marches",
];

fn get_full_name(name: &str, form_name: &str, rng: &mut StdRng) -> String {
    if form_name.is_empty() {
        return name.to_string();
    }
    if name.is_empty() {
        return format!("The {form_name}");
    }
    let adjective_form = ADJ_FORMS.contains(&form_name) && !name.contains(['-', ' ']);
    if adjective_form {
        format!("{} {form_name}", get_adjective(name, rng))
    } else {
        format!("{form_name} of {name}")
    }
}

fn median_of(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[mid - 1] + values[mid]) / 2.0
    } else {
        values[mid]
    }
}

/// Generate bilateral diplomatic relations between states.
/// Historical campaigns against each neighbor (JS `generateCampaigns`).
fn generate_campaigns(
    states: &mut [State],
    names: &mut crate::modules::names::NameGenerator,
    rng: &mut StdRng,
    year: u32,
) {
    for i in 1..states.len() {
        let culture_short = names.get_base_short(states[i].culture_id as usize, rng);
        let neighbor_ids: Vec<u32> = if states[i].neighbors.is_empty() {
            vec![0]
        } else {
            states[i].neighbors.clone()
        };

        for neighbor in neighbor_ids {
            let counterpart = usize::try_from(neighbor).unwrap_or(0);
            let base_name = if neighbor != 0
                && chance(0.8, rng)
                && let Some(other) = states.get(counterpart)
            {
                other.name.clone()
            } else {
                culture_short.clone()
            };
            let name = format!("{} {}", get_adjective(&base_name, rng), weighted_war(rng));

            let start = gauss_clamped(
                rng,
                f64::from(year.saturating_sub(100)),
                150.0,
                1.0,
                f64::from(year.saturating_sub(6)),
                0,
            ) as u32;
            let end_bound = year.saturating_sub(start).saturating_sub(1).max(1);
            let end = start + gauss_clamped(rng, 4.0, 5.0, 1.0, f64::from(end_bound), 0) as u32;
            states[i].campaigns.push(Campaign {
                name,
                start,
                end: Some(end),
                attacker: None,
                defender: None,
            });
        }
        states[i].campaigns.sort_by_key(|c| c.start);
    }
}

/// Weighted war nouns (JS `wars` table).
fn weighted_war(rng: &mut StdRng) -> &'static str {
    const WARS: &[(&str, u32)] = &[
        ("War", 6),
        ("Conflict", 2),
        ("Campaign", 4),
        ("Invasion", 2),
        ("Conquest", 1),
        ("Hostilities", 1),
        ("Engagement", 1),
        ("Occupation", 1),
        ("Revolt", 1),
        ("Rebellion", 1),
        ("Crusade", 1),
        ("Clash", 1),
        ("Skirmish", 1),
        ("Attack", 1),
        ("Raid", 1),
        ("Defense", 1),
        ("Offensive", 1),
        ("Onslaught", 1),
        ("Aggression", 1),
        ("Operation", 1),
        ("Blitz", 1),
        ("Incursion", 1),
    ];
    weighted_choice(rng, WARS).copied().unwrap_or("War")
}

/// Ongoing war declarations between rivals (JS tail of `generateDiplomacy`).
///
/// An independent attacker with a Rival declares when the defender is not
/// clearly stronger; both sides record the same ongoing campaign
/// (`end: None`) which invasion zones later consume.
fn declare_wars(states: &mut [State], rng: &mut StdRng, year: u32) {
    for attacker in 1..states.len() {
        let rival_partners: Vec<usize> = states[attacker]
            .diplomacy
            .iter()
            .filter(|(_, r)| *r == DiplomacyRelation::Rival)
            .map(|(other, _)| usize::try_from(*other).unwrap_or(0))
            .filter(|&d| d > 0 && d < states.len())
            .collect();
        if rival_partners.is_empty() {
            continue;
        }
        if states[attacker]
            .diplomacy
            .iter()
            .any(|(_, r)| *r == DiplomacyRelation::Enemy)
        {
            continue; // already at war
        }

        let defender = rival_partners[rng.random_range(0..rival_partners.len())];
        let attack_power = states[attacker].area * states[attacker].expansionism;
        let defense_power = states[defender].area * states[defender].expansionism;
        if attack_power < defense_power * gauss_clamped(rng, 1.6, 0.8, 0.0, 10.0, 2) {
            continue; // defender is too strong
        }

        let attacker_name = states[attacker].name.clone();
        let defender_name = states[defender].name.clone();
        let name = format!("{attacker_name}-{}ian War", trim_vowels(&defender_name, 3));
        let start = year.saturating_sub(gauss_clamped(rng, 2.0, 3.0, 0.0, 10.0, 0) as u32);
        let campaign = Campaign {
            name,
            start,
            end: None,
            attacker: Some(attacker as u32),
            defender: Some(defender as u32),
        };
        states[attacker].campaigns.push(campaign.clone());
        states[defender].campaigns.push(campaign);

        // JS escalates the pair to open war.
        for (other, relation) in &mut states[attacker].diplomacy {
            if usize::try_from(*other).unwrap_or(0) == defender {
                *relation = DiplomacyRelation::Enemy;
            }
        }
        for (other, relation) in &mut states[defender].diplomacy {
            if usize::try_from(*other).unwrap_or(0) == attacker {
                *relation = DiplomacyRelation::Enemy;
            }
        }
    }
}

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
