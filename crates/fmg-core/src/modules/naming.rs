//! Deferred cultural naming pass (JS `Rivers.specify` + lake naming).
//!
//! Runs late in the pipeline once cultures exist so rivers and lakes receive
//! culture-flavored proper names, replacing the placeholder empties left by
//! earlier stages.

use rand::rngs::StdRng;

use crate::modules::names::NameGenerator;
use crate::pack::{Pack, River};

const SEA_LEVEL: u8 = 20;

/// Weighted type nouns for main-stem rivers (JS `riverTypes.main`).
const MAIN_BIG: &[(&str, u32)] = &[("River", 1)];
const MAIN_SMALL: &[(&str, u32)] = &[("Creek", 9), ("River", 3), ("Brook", 3), ("Stream", 1)];
/// Fork/tributary nouns (JS `riverTypes.fork`).
const FORK_BIG: &[(&str, u32)] = &[("Fork", 1)];
const FORK_SMALL: &[(&str, u32)] = &[("Branch", 1)];

/// Name every river and resolve its basin root (JS `specify`).
///
/// Type nouns split on fork-vs-main and small-vs-big where "small" is below
/// the 15th-percentile river length.
pub fn specify_rivers(pack: &mut Pack, names: &mut NameGenerator, rng: &mut StdRng) {
    if pack.rivers.is_empty() {
        return;
    }

    let mut lengths: Vec<f64> = pack.rivers.iter().map(|r| r.length).collect();
    lengths.sort_by(|a, b| a.total_cmp(b));
    let threshold_index = ((pack.rivers.len() as f64) * 0.15).ceil() as usize;
    let small_length = lengths
        .get(threshold_index.min(lengths.len() - 1))
        .copied()
        .unwrap_or(0.0);

    // Resolve basins iteratively (parent chains are acyclic by construction).
    let mut basins: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    fn basin_of(
        index: u32,
        rivers: &[River],
        memo: &mut std::collections::HashMap<u32, u32>,
    ) -> u32 {
        if let Some(&b) = memo.get(&index) {
            return b;
        }
        let parent = rivers
            .iter()
            .find(|r| r.index == index)
            .map_or(0, |r| r.parent_index);
        let root = if parent == 0 || parent == index {
            index
        } else {
            basin_of(parent, rivers, memo)
        };
        memo.insert(index, root);
        root
    }
    for river in &pack.rivers {
        let root = basin_of(river.index, &pack.rivers, &mut basins);
        basins.insert(river.index, root);
    }

    let nth = |rng: &mut StdRng, pool: &[(&'static str, u32)]| -> &'static str {
        crate::utils::probability_utils::weighted_choice(rng, pool)
            .copied()
            .unwrap_or("River")
    };

    for river in pack.rivers.iter_mut() {
        let mouth_culture = pack.cells.culture_ids[river.mouth_cell as usize];
        river.name = names.get_base_short(mouth_culture as usize, rng);

        let is_small = river.length < small_length;
        // JS rolls each(3): every third river with a distinct parent is a fork.
        let is_fork =
            river.index % 3 == 0 && river.parent_index != 0 && river.parent_index != river.index;
        river.river_type = match (is_fork, is_small) {
            (true, true) => nth(rng, FORK_SMALL),
            (true, false) => nth(rng, FORK_BIG),
            (false, true) => nth(rng, MAIN_SMALL),
            (false, false) => nth(rng, MAIN_BIG),
        }
        .to_string();
    }
}

/// Give every lake a proper name drawn from the nearest land culture
/// (JS `Lakes.getName`). Shoreline heights were already assigned by
/// `assign_lake_heights`.
pub fn name_lakes(pack: &mut Pack, names: &mut NameGenerator, rng: &mut StdRng) {
    let first_cells: Vec<u32> = pack.features.iter().map(|f| f.first_cell).collect();

    for feature in pack.features.iter_mut() {
        if feature.kind != crate::modules::features::FeatureKind::Lake {
            continue;
        }
        let index = feature.index as usize;
        if index >= first_cells.len() {
            continue;
        }
        let first_cell = first_cells[index] as usize;
        if first_cell >= pack.cells.len() {
            continue;
        }
        let land_neighbor = pack.cells.neighboring_cells[first_cell]
            .iter()
            .find(|&&nb| pack.cells.heights[nb as usize] >= SEA_LEVEL)
            .copied();
        let Some(land_cell) = land_neighbor else {
            continue;
        };
        let culture_id = pack.cells.culture_ids[land_cell as usize];
        let proper = names.get_base_short(culture_id as usize, rng);
        feature.name.get_or_insert(proper);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn river_type_tables_are_weighted() {
        assert_eq!(MAIN_BIG.len(), 1);
        assert!(MAIN_SMALL.iter().any(|&(name, _)| name == "Creek"));
        assert!(FORK_SMALL.iter().all(|&(name, _)| name == "Branch"));
    }
}
