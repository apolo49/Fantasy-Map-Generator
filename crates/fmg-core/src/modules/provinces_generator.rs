//! Province generation: sub-state territorial divisions anchored at burgs.
//!
//! Port of `provinces-generator.js`. Each state receives 2+ provinces grown
//! outward from its burgs via a cost-bounded priority flood, followed by a
//! border-justification pass and "wild"/colonial provinces for leftover cells.
//!
//! Deferred from the JS original: coats of arms (milestone D1), province
//! colors (renderer concern), and locked-province regeneration (editor-only).

use std::collections::BinaryHeap;

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{Burg, Province};
use crate::modules::features::{UNMARKED, WATER_COAST};
use crate::modules::names::NameGenerator;
use crate::options::GenerationOptions;
use crate::pack::Pack;
use crate::utils::probability_utils::{gauss_clamped, weighted_choice};

const SEA_LEVEL: u8 = 20;

/// Province form names by state government form, mirroring the JS `forms`
/// table. Weights are relative probabilities.
const FORMS: &[(&str, &[(&str, u32)])] = &[
    (
        "Monarchy",
        &[
            ("County", 22),
            ("Earldom", 6),
            ("Shire", 2),
            ("Landgrave", 2),
            ("Margrave", 2),
        ],
    ),
    (
        "Republic",
        &[
            ("Province", 6),
            ("Department", 2),
            ("Governorate", 2),
            ("District", 1),
        ],
    ),
    ("Theocracy", &[("Parish", 3), ("Deanery", 1)]),
    (
        "Union",
        &[
            ("Province", 1),
            ("State", 1),
            ("Canton", 1),
            ("Republic", 1),
            ("County", 1),
        ],
    ),
    (
        "Anarchy",
        &[
            ("Council", 1),
            ("Commune", 1),
            ("Community", 1),
            ("Tribe", 1),
        ],
    ),
    (
        "Wild",
        &[
            ("Territory", 10),
            ("Land", 5),
            ("Region", 2),
            ("Tribe", 1),
            ("Clan", 1),
            ("Area", 1),
        ],
    ),
];

/// Priority-flood entry; `Ord` is reversed so `BinaryHeap` pops cheapest first.
#[derive(Debug, Clone, PartialEq)]
struct QueueEntry {
    cell: usize,
    province: u32,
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

/// Generate provinces for every state and fill `cells.province_ids`.
///
/// # Arguments
///
/// * `pack` - Pack graph with states, burgs, cultures, and heights populated
/// * `options` - Generation options (`provinces_ratio` drives density)
/// * `rng` - Deterministic RNG
/// * `names` - Name generator used for culture-flavored province names
pub fn generate_provinces(
    pack: &mut Pack,
    options: &GenerationOptions,
    rng: &mut StdRng,
    names: &mut NameGenerator,
) {
    let cell_count = pack.cells.len();
    let ratio = options.provinces_ratio;
    let max_growth = if ratio >= 100.0 {
        1000.0
    } else {
        gauss_clamped(rng, 20.0, 5.0, 5.0, 100.0, 0) * ratio.sqrt()
    };

    let mut provinces: Vec<Province> = vec![Province::default()]; // index 0 = "no province"
    let mut province_ids = vec![0_u32; cell_count];
    let mut forms_used: Vec<Vec<(&'static str, u32)>> = vec![Vec::new(); pack.states.len()];

    // -- 1. Seed one province per selected burg of each state --
    for state in pack.states.iter().skip(1) {
        let state_id = i32::from(state.index as i16);
        let mut candidates: Vec<&Burg> = pack
            .burgs
            .iter()
            .skip(1)
            .filter(|b| b.state_id == state_id && province_ids[b.cell as usize] == 0)
            .collect();
        if candidates.len() < 2 {
            continue;
        }
        candidates.sort_by(|a, b| b.population.total_cmp(&a.population));
        let count = (((candidates.len() as f64 * ratio) / 100.0).ceil() as usize)
            .clamp(2, candidates.len());

        forms_used[state.index as usize] = forms_for(state.form).to_vec();

        for &burg in candidates.iter().take(count) {
            let named_after_burg = rng.random_bool(0.5);
            let name = if named_after_burg {
                burg.name.clone()
            } else {
                let short = names.get_base_short(state.culture_id as usize, rng);
                names.get_state_name(&short, state.culture_id as usize, rng)
            };
            pick_form(&mut forms_used[state.index as usize], rng); // diversify later draws

            // Province arms inherit from the founding burg (JS kinship .8/.4).
            let kinship = if named_after_burg { 0.8 } else { 0.4 };
            let coa_type = if burg.burg_type == "Generic" {
                "City"
            } else {
                burg.burg_type.as_str()
            };
            let parent_arms = burg.coa.clone();
            let province_coa = crate::modules::coa::generate_coa(
                parent_arms.as_ref(),
                kinship,
                0.0,
                coa_type,
                None,
                rng,
            );

            let index = provinces.len() as u32;
            province_ids[burg.cell as usize] = index;
            provinces.push(Province {
                index,
                name,
                state_id: state.index,
                pole_cell: burg.cell,
                burgs: vec![burg.index],
                area: 0.0,
                population: 0.0,
                coa: Some(province_coa),
                color_index: state.color_index,
            });
        }
    }

    // -- 2. Expand provinces across same-state land (shallow water allowed) --
    expand_provinces(pack, queue_from(&provinces), max_growth, &mut province_ids);

    // -- 3. Justify borders: adopt a dominant neighbor when isolated --
    let justified = justify_borders(pack, &province_ids);
    let _ = justified; // border polish is cosmetic; ids stay stable for wild pass

    // -- 4. Wild/colonial provinces for still-unassigned state cells --
    generate_wild_provinces(
        pack,
        max_growth,
        rng,
        names,
        &mut provinces,
        &mut province_ids,
    );

    pack.cells.province_ids = province_ids;

    roll_up_stats(pack, &mut provinces);
    pack.provinces = provinces;

    log::info!(
        "provinces generated: {}",
        pack.provinces.len().saturating_sub(1)
    );
}

/// Seed the priority queue with every province center at zero cost.
fn queue_from(provinces: &[Province]) -> BinaryHeap<QueueEntry> {
    provinces
        .iter()
        .skip(1)
        .map(|p| QueueEntry {
            cell: p.pole_cell as usize,
            province: p.index,
            cost: 0.0,
        })
        .collect()
}

/// Multi-source cost-bounded growth assigning land cells to provinces.
fn expand_provinces(
    pack: &Pack,
    mut queue: BinaryHeap<QueueEntry>,
    max_growth: f64,
    province_ids: &mut [u32],
) {
    let mut best_cost = vec![f64::INFINITY; pack.cells.len()];
    while let Some(entry) = queue.pop() {
        if entry.cost > best_cost[entry.cell] {
            continue;
        }
        best_cost[entry.cell] = entry.cost;
        for &neighbor_id in &pack.cells.neighboring_cells[entry.cell] {
            let neighbor = neighbor_id as usize;
            let height = pack.cells.heights[neighbor];
            let is_land = height >= SEA_LEVEL;
            if !is_land && pack.cells.coast_distances[neighbor] != WATER_COAST {
                continue; // deep ocean blocks expansion
            }
            if is_land && pack.cells.state_ids[neighbor] != pack.cells.state_ids[entry.cell] {
                continue;
            }
            if province_ids[neighbor] != 0 {
                continue;
            }
            let step_cost = match height {
                h if h >= 70 => 100.0,
                h if h >= 50 => 30.0,
                h if h >= SEA_LEVEL => 10.0,
                _ => 100.0,
            };
            let total = entry.cost + step_cost;
            if total > max_growth || total >= best_cost[neighbor] {
                continue;
            }
            if is_land {
                province_ids[neighbor] = entry.province;
                best_cost[neighbor] = total;
                queue.push(QueueEntry {
                    cell: neighbor,
                    province: entry.province,
                    cost: total,
                });
            }
        }
    }
}

/// Flip cells whose neighbors mostly belong to one other same-state province.
///
/// Returns the polished id map; caller decides whether to adopt it.
fn justify_borders(pack: &Pack, province_ids: &[u32]) -> Vec<u32> {
    let mut justified = province_ids.to_vec();

    for cell in 0..pack.cells.len() {
        if pack.cells.burg_ids[cell] != 0 {
            continue;
        }
        let own_state = pack.cells.state_ids[cell];
        let neighbor_provinces: Vec<u32> = pack.cells.neighboring_cells[cell]
            .iter()
            .filter(|&&n| pack.cells.state_ids[n as usize] == own_state)
            .map(|&n| province_ids[n as usize])
            .collect();

        let adversaries: Vec<u32> = neighbor_provinces
            .iter()
            .copied()
            .filter(|p| *p != province_ids[cell] && *p != 0)
            .collect();
        if adversaries.len() < 2 {
            continue;
        }
        let buddies = neighbor_provinces
            .iter()
            .filter(|p| **p == province_ids[cell])
            .count();
        if buddies > 2 {
            continue;
        }

        let mut competitors: Vec<(u32, usize)> = Vec::new();
        for p in adversaries {
            match competitors.iter_mut().find(|(key, _)| key == &p) {
                Some((_, count)) => *count += 1,
                None => competitors.push((p, 1)),
            }
        }
        let max_count = competitors.iter().map(|(_, c)| *c).max().unwrap_or(0);
        if buddies >= max_count {
            continue;
        }
        if let Some(&(dominant, _)) = competitors.iter().max_by_key(|(_, count)| *count) {
            justified[cell] = dominant;
        }
    }

    justified
}

/// Create "wild" provinces covering any state cells the main expansion missed,
/// including overseas colonies named after their home country.
fn generate_wild_provinces(
    pack: &mut Pack,
    max_growth: f64,
    rng: &mut StdRng,
    names: &mut NameGenerator,
    provinces: &mut Vec<Province>,
    province_ids: &mut [u32],
) {
    let states = pack.states.clone();
    for state in states.iter().skip(1) {
        loop {
            let unassigned: Vec<usize> = (0..pack.cells.len())
                .filter(|&c| {
                    pack.cells.state_ids[c] == i16::try_from(state.index).unwrap_or(i16::MAX)
                        && province_ids[c] == 0
                })
                .collect();
            if unassigned.is_empty() {
                break;
            }

            let center = unassigned
                .iter()
                .find(|&&c| pack.cells.burg_ids[c] != 0)
                .copied()
                .unwrap_or(unassigned[0]);

            let index = provinces.len() as u32;
            expand_single_province(pack, center, index, state.index, max_growth, province_ids);

            let capital_cell = pack
                .burgs
                .get(state.capital_burg as usize)
                .map_or(center, |b| b.cell as usize);
            let colony = !is_passable_within_state(pack, capital_cell, center);

            let burg_id = pack.cells.burg_ids[center];
            let burg_name = if burg_id != 0 {
                pack.burgs.get(burg_id as usize).map(|b| b.name.clone())
            } else {
                None
            };
            let name = if colony && rng.random_bool(0.8) {
                format!("New {}", state.name)
            } else if let Some(burg_name) = burg_name.filter(|_| rng.random_bool(0.5)) {
                burg_name
            } else {
                let short = names.get_base_short(state.culture_id as usize, rng);
                names.get_state_name(&short, state.culture_id as usize, rng)
            };

            // Form selection kept for rng-stream parity with the JS port.
            let _form_name = weighted_choice(rng, forms_for("Wild"))
                .copied()
                .unwrap_or("Territory");

            // Wild arms: colony/island dominions of the state (JS wild block).
            let dominion = if colony {
                0.95
            } else if single_isle_like(pack, center) {
                0.7
            } else {
                0.3
            };
            let burg_type_at = if burg_id != 0 {
                pack.burgs
                    .get(burg_id as usize)
                    .map_or("Generic", |b| b.burg_type.as_str())
                    .to_string()
            } else {
                "Generic".to_string()
            };
            let state_arms = state.coa.clone();
            let wild_coa = crate::modules::coa::generate_coa(
                state_arms.as_ref(),
                0.4,
                dominion,
                &burg_type_at,
                None,
                rng,
            );

            provinces.push(Province {
                index,
                name,
                state_id: state.index,
                pole_cell: center as u32,
                burgs: Vec::new(),
                area: 0.0,
                population: 0.0,
                coa: Some(wild_coa),
                color_index: state.color_index,
            });
        }
    }
}

/// Refine each province's `pole_cell` to the pole of inaccessibility of its
/// outline (JS `Provinces.getPoles` + `getPolesOfInaccessibility`).
///
/// Boundary vertices are those shared by cells inside and outside the same
/// province; walking their adjacency traces the outline ring. Rings smaller
/// than three points are skipped; tiny provinces keep their anchor burg.
pub fn refine_province_poles(pack: &mut Pack) {
    let vertex_count = pack.vertices.coordinates.len();
    let ids = pack.cells.province_ids.clone();

    let is_boundary = |v: usize| -> bool {
        let Some(members) = pack.vertices.member_cells.get(v) else {
            return false;
        };
        let mut inside = 0_usize;
        let mut outside = 0_usize;
        for &cell in members {
            if (cell as usize) < ids.len() && ids[cell as usize] != 0 {
                inside += 1;
            } else {
                outside += 1;
            }
        }
        inside > 0 && outside > 0
    };

    let mut visited = vec![false; vertex_count];
    let mut pole_cells: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();

    for v0 in 0..vertex_count {
        if visited[v0] || !is_boundary(v0) {
            continue;
        }

        // Ordered walk around this boundary ring.
        let mut ring: Vec<usize> = Vec::new();
        let mut previous: Option<usize> = None;
        let mut current = v0;
        loop {
            visited[current] = true;
            ring.push(current);
            let next = pack.vertices.neighboring_vertices[current]
                .iter()
                .map(|&nv| nv as usize)
                .find(|&nv| Some(nv) != previous && is_boundary(nv));
            match next {
                Some(nv) => {
                    previous = Some(current);
                    current = nv;
                    if current == v0 || ring.len() > vertex_count {
                        break;
                    }
                }
                None => break,
            }
        }
        if ring.len() < 3 {
            continue;
        }

        // Majority province for this ring.
        let mut counts: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
        for &v in &ring {
            for &cell in &pack.vertices.member_cells[v] {
                let pid = ids.get(cell as usize).copied().unwrap_or(0);
                if pid != 0 {
                    *counts.entry(pid).or_insert(0) += 1;
                }
            }
        }
        let Some((province_id, _count)) = counts.iter().max_by_key(|(_, count)| *count) else {
            continue;
        };
        let province_id = *province_id;

        let ring_points: Vec<fmg_geom::Point> = ring
            .iter()
            .map(|&v| pack.vertices.coordinates[v].clone())
            .collect();
        let (pole, _) = fmg_geom::label::pole_of_inaccessibility_multi(&[ring_points], 20.0);

        // Snap: nearest member-cell center of this province.
        let mut best: Option<(f64, u32)> = None;
        for cell in 0..pack.cells.len() {
            if pack.cells.province_ids[cell] != province_id {
                continue;
            }
            let c = &pack.cells.center_points[cell];
            let d = (c.x - pole.x) * (c.x - pole.x) + (c.y - pole.y) * (c.y - pole.y);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, cell as u32));
            }
        }
        if let Some((_, cell)) = best {
            pole_cells.insert(province_id, cell);
        }
    }

    for province in pack.provinces.iter_mut().skip(1) {
        if let Some(&cell) = pole_cells.get(&province.index) {
            province.pole_cell = cell;
        }
    }
}

/// Grow one wild province from `center` into unassigned cells of its state./// Grow one wild province from `center` into unassigned cells of its state.
///
/// Cost bands favor own-state land (3) over foreign land (20) and coastal
/// water (10) over deep ocean (30), letting island chains coalesce.
/// Single-island heuristic for dominion rolls: anchor sits on a land feature
/// with no other same-state land neighbors beyond the blob (JS singleIsle).
fn single_isle_like(pack: &Pack, center: usize) -> bool {
    let feature = pack.cells.feature_ids[center];
    pack.cells.neighboring_cells[center]
        .iter()
        .all(|&nb| pack.cells.feature_ids[nb as usize] == feature)
}
fn expand_single_province(
    pack: &Pack,
    center: usize,
    province_index: u32,
    state_index: u32,
    max_growth: f64,
    province_ids: &mut [u32],
) {
    let target_state = i16::try_from(state_index).unwrap_or(i16::MAX);
    let mut queue = BinaryHeap::new();
    let mut best_cost = vec![f64::INFINITY; pack.cells.len()];
    province_ids[center] = province_index;
    best_cost[center] = 0.0;
    queue.push(QueueEntry {
        cell: center,
        province: province_index,
        cost: 0.0,
    });

    while let Some(entry) = queue.pop() {
        if entry.cost > best_cost[entry.cell] {
            continue;
        }
        best_cost[entry.cell] = entry.cost;
        for &neighbor_id in &pack.cells.neighboring_cells[entry.cell] {
            let neighbor = neighbor_id as usize;
            if province_ids[neighbor] != 0 {
                continue;
            }
            let is_land = pack.cells.heights[neighbor] >= SEA_LEVEL;
            let neighbor_state = pack.cells.state_ids[neighbor];
            if neighbor_state != 0 && neighbor_state != target_state {
                continue;
            }
            let step_cost = if is_land {
                if neighbor_state == target_state {
                    3.0
                } else {
                    20.0
                }
            } else if pack.cells.coast_distances[neighbor] != UNMARKED {
                10.0
            } else {
                30.0
            };
            let total = entry.cost + step_cost;
            if total > max_growth || total >= best_cost[neighbor] {
                continue;
            }
            if is_land && neighbor_state == target_state {
                province_ids[neighbor] = province_index;
                best_cost[neighbor] = total;
                queue.push(QueueEntry {
                    cell: neighbor,
                    province: province_index,
                    cost: total,
                });
            }
        }
    }
}

/// Land route within one state between two cells (used for colony detection).
fn is_passable_within_state(pack: &Pack, from: usize, to: usize) -> bool {
    if pack.cells.feature_ids[from] != pack.cells.feature_ids[to] {
        return false;
    }
    let state = pack.cells.state_ids[from];
    let mut visited = vec![false; pack.cells.len()];
    let mut stack = vec![from];
    visited[from] = true;
    while let Some(current) = stack.pop() {
        if current == to {
            return true;
        }
        for &neighbor in &pack.cells.neighboring_cells[current] {
            let n = neighbor as usize;
            if visited[n] || pack.cells.heights[n] < SEA_LEVEL || pack.cells.state_ids[n] != state {
                continue;
            }
            visited[n] = true;
            stack.push(n);
        }
    }
    false
}

/// Sum area and population over member cells for each province.
fn roll_up_stats(pack: &Pack, provinces: &mut [Province]) {
    let mut areas = vec![0_f64; provinces.len()];
    let mut populations = vec![0_f64; provinces.len()];
    for cell in 0..pack.cells.len() {
        let province_id = pack.cells.province_ids[cell] as usize;
        if province_id == 0 || province_id >= provinces.len() {
            continue;
        }
        areas[province_id] += f64::from(pack.cells.polygon_areas[cell]);
        populations[province_id] += f64::from(pack.cells.rural_population[cell]);
        let burg_id = pack.cells.burg_ids[cell];
        if burg_id != 0
            && let Some(burg) = pack.burgs.get(burg_id as usize)
        {
            populations[province_id] += burg.population * 10.0;
        }
    }
    for (province, (area, population)) in
        provinces.iter_mut().zip(areas.into_iter().zip(populations))
    {
        province.area = area;
        province.population = population;
    }
}

/// Look up the weighted form pool for a government form, defaulting to the
/// "Wild" table for unknown values.
fn forms_for(form: &str) -> &'static [(&'static str, u32)] {
    FORMS
        .iter()
        .find(|(key, _)| *key == form)
        .map(|(_, pool)| *pool)
        .unwrap_or(FORMS[5].1)
}

/// Draw a form from the pool, then raise its weight so repeated draws within
/// one state diversify (JS bumps the chosen weight by 10).
fn pick_form(pool: &mut [(&'static str, u32)], rng: &mut StdRng) {
    if let Some(form) = weighted_choice(rng, pool).copied()
        && let Some(entry) = pool.iter_mut().find(|(name, _)| *name == form)
    {
        entry.1 += 10;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn forms_table_covers_government_forms_with_wild_fallback() {
        for form in ["Monarchy", "Republic", "Theocracy", "Union", "Anarchy"] {
            assert!(!forms_for(form).is_empty(), "{form} pool empty");
        }
        assert_eq!(forms_for("Nonexistent"), forms_for("Wild"));
    }

    #[test]
    fn pick_form_raises_weight_of_chosen_entry() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut pool: Vec<(&'static str, u32)> = vec![("County", 1), ("Shire", 1)];
        pick_form(&mut pool, &mut rng);

        let bumped = pool.iter().any(|&(_, weight)| weight > 1);
        assert!(bumped, "chosen form must gain weight");
        let total: u32 = pool.iter().map(|(_, w)| w).sum();
        assert!(total > 2);
    }

    #[test]
    fn queue_orders_entries_cheapest_first() {
        let mut heap = BinaryHeap::from([
            QueueEntry {
                cell: 1,
                province: 1,
                cost: 30.0,
            },
            QueueEntry {
                cell: 2,
                province: 2,
                cost: 10.0,
            },
            QueueEntry {
                cell: 3,
                province: 3,
                cost: 20.0,
            },
        ]);
        assert_eq!(heap.pop().map(|e| e.cell), Some(2));
        assert_eq!(heap.pop().map(|e| e.cell), Some(3));
        assert_eq!(heap.pop().map(|e| e.cell), Some(1));
    }
}
