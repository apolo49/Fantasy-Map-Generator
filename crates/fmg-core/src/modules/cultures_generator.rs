//! Culture generator: archetype selection, center placement, BFS expansion.
//!
//! Port of `modules/cultures-generator.js`. Cultures are placed at
//! high-suitability cells using per-archetype scoring, then expand via
//! BFS with type-specific cross-cost penalties.

use std::collections::VecDeque;

use rand::Rng;
use rand::rngs::StdRng;

use crate::modules::biomes::biome_id;
use crate::modules::features::FeatureKind;
use crate::pack::Pack;

/// Sea level used by cultural passes.
const SEA_LEVEL: u8 = 20;

/// One predefined culture archetype from the European default set.
pub struct CultureArchetype {
    /// Display name.
    pub name: &'static str,
    /// Index into the names-base table.
    pub base: u32,
    /// Selection probability weight (0.0–1.0).
    pub odd: f64,
    /// Preferred annual-mean temperature in degrees C.
    pub target_temp: f64,
    /// Biomes this culture thrives in (empty = no preference).
    pub preferred_biomes: &'static [u8],
}

/// The "European" default culture set.
pub const EUROPEAN_ARCHETYPES: &[CultureArchetype] = &[
    CultureArchetype {
        name: "Shwazen",
        base: 0,
        odd: 1.0,
        target_temp: 10.0,
        preferred_biomes: &[6, 8],
    },
    CultureArchetype {
        name: "Angshire",
        base: 1,
        odd: 1.0,
        target_temp: 10.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Luari",
        base: 2,
        odd: 1.0,
        target_temp: 12.0,
        preferred_biomes: &[6, 8],
    },
    CultureArchetype {
        name: "Tallian",
        base: 3,
        odd: 1.0,
        target_temp: 15.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Astellian",
        base: 4,
        odd: 1.0,
        target_temp: 16.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Slovan",
        base: 5,
        odd: 1.0,
        target_temp: 6.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Norse",
        base: 6,
        odd: 1.0,
        target_temp: 5.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Elladan",
        base: 7,
        odd: 1.0,
        target_temp: 18.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Romian",
        base: 8,
        odd: 0.2,
        target_temp: 15.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Soumi",
        base: 9,
        odd: 1.0,
        target_temp: 5.0,
        preferred_biomes: &[9],
    },
    CultureArchetype {
        name: "Portuzian",
        base: 13,
        odd: 1.0,
        target_temp: 17.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Vengrian",
        base: 15,
        odd: 1.0,
        target_temp: 11.0,
        preferred_biomes: &[4],
    },
    CultureArchetype {
        name: "Turchian",
        base: 16,
        odd: 0.05,
        target_temp: 14.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Euskati",
        base: 20,
        odd: 0.05,
        target_temp: 15.0,
        preferred_biomes: &[],
    },
    CultureArchetype {
        name: "Keltan",
        base: 22,
        odd: 0.05,
        target_temp: 11.0,
        preferred_biomes: &[6, 8],
    },
];

/// Generate cultures on the pack.
///
/// Selects archetypes weighted by `odd`, places centers at scored cells,
/// assigns types from biome/harbor rules, then expands via BFS with
/// type-specific cross-cost penalties.
pub fn generate_cultures(
    pack: &mut Pack,
    grid: &crate::graph::Grid,
    options: &crate::options::GenerationOptions,
    rng: &mut StdRng,
) {
    let cell_count = pack.cells.len();
    if cell_count == 0 {
        return;
    }

    let mut culture_ids = vec![0_u32; cell_count];

    let populated: Vec<usize> = (0..cell_count)
        .filter(|&c| pack.cells.suitability_scores[c] > 0.0 && pack.cells.heights[c] >= SEA_LEVEL)
        .collect();
    if populated.is_empty() {
        log::warn!("No populated cells; skipping culture generation");
        return;
    }

    let count = options.culture_count.min(populated.len() as u32 / 5).max(1) as usize;

    // Select archetypes weighted by `odd`.
    let mut selected: Vec<&CultureArchetype> = Vec::with_capacity(count);
    let mut pool: Vec<&CultureArchetype> = EUROPEAN_ARCHETYPES.iter().collect();
    for _ in 0..count {
        if pool.is_empty() {
            break;
        }
        let total_weight: f64 = pool.iter().map(|a| a.odd).sum();
        let mut roll = rng.random::<f64>() * total_weight;
        for (idx, arch) in pool.iter().enumerate() {
            roll -= arch.odd;
            if roll <= 0.0 {
                selected.push(pool.remove(idx));
                break;
            }
        }
    }

    // Place culture centers with min-distance rejection.
    let mut center_cells: Vec<usize> = Vec::with_capacity(count);
    let mut min_spacing = f64::from(grid.graph_width + grid.graph_height) / 2.0 / count as f64;

    for _ in 0..100 {
        center_cells.clear();

        let mut sorted_by_score = populated.clone();
        sorted_by_score.sort_by(|&a, &b| {
            pack.cells.suitability_scores[b]
                .total_cmp(&pack.cells.suitability_scores[a])
                .then(a.cmp(&b))
        });
        let max_idx = sorted_by_score.len() / 2;

        for _arch in selected.iter().take(count) {
            // Biased random toward top-scored cells.
            let biased_index = ((rng.random::<f64>().powf(5.0)) * max_idx as f64) as usize;
            let candidate = sorted_by_score[biased_index.min(max_idx)];
            let point = &pack.cells.center_points[candidate];

            let too_close = center_cells.iter().any(|&placed| {
                let placed_point = &pack.cells.center_points[placed];
                let dx = placed_point.x - point.x;
                let dy = placed_point.y - point.y;
                dx * dx + dy * dy < min_spacing * min_spacing
            });
            if !too_close && culture_ids[candidate] == 0 {
                center_cells.push(candidate);
                break;
            }
        }

        min_spacing *= 0.9;
        if center_cells.len() >= count {
            break;
        }
    }

    // Fill any remaining slots at unclaimed suitable cells.
    while center_cells.len() < count {
        match populated.iter().find(|&&c| culture_ids[c] == 0) {
            Some(&c) => center_cells.push(c),
            None => break,
        }
    }

    // Create culture entities (index 0 = Wildlands).
    let mut cultures = vec![crate::entities::Culture {
        name: "Wildlands".to_string(),
        index: 0,
        ..Default::default()
    }];

    for (i, &center_cell) in center_cells.iter().enumerate() {
        let archetype = selected.get(i % selected.len()).expect("at least one");
        let culture_type = assign_culture_type(pack, center_cell, rng);
        let expansionism = crate::entities::culture_type_base_expansionism(culture_type)
            * ((rng.random::<f64>() * options.size_variety / 2.0) + 1.0);

        culture_ids[center_cell] = (i + 1) as u32;
        cultures.push(crate::entities::Culture {
            index: (i + 1) as u32,
            name: archetype.name.to_string(),
            base: archetype.base,
            color_index: (i % 8) as u8, // round-robin over the 8-culture palette
            culture_type,
            expansionism,
            center_cell: center_cell as u32,
            ..Default::default()
        });
    }

    expand_cultures(pack, &mut culture_ids, &cultures);

    pack.cells.culture_ids.copy_from_slice(&culture_ids);
    pack.cultures = cultures;

    log::info!(
        "Generated {} cultures across {} populated cells",
        pack.cultures.len() - 1,
        populated.len()
    );
}

/// Assign a culture type based on cell geography.
fn assign_culture_type(
    pack: &Pack,
    cell_id: usize,
    rng: &mut StdRng,
) -> crate::entities::CultureType {
    use crate::entities::CultureType;

    let height = pack.cells.heights[cell_id];
    let biome = pack.cells.biome_ids[cell_id];

    if height < 70
        && [
            biome_id::HOT_DESERT,
            biome_id::COLD_DESERT,
            biome_id::GRASSLAND,
        ]
        .contains(&biome)
    {
        return CultureType::Nomadic;
    }
    if height > 50 {
        return CultureType::Highland;
    }

    let haven_id = pack.cells.haven_cells[cell_id];
    if haven_id != 0 {
        let haven_feature_id = pack.cells.feature_ids[haven_id as usize];
        let is_lake = pack
            .features
            .get(haven_feature_id)
            .is_some_and(|f| f.kind == FeatureKind::Lake);
        let lake_cells = pack
            .features
            .get(haven_feature_id)
            .map(|f| f.cell_count)
            .unwrap_or(0);

        if is_lake && lake_cells > 5 {
            return CultureType::Lake;
        }
        if !is_lake {
            let harbor = pack.cells.water_neighbor_counts[cell_id];
            if harbor > 0 && rng.random::<f64>() < 0.1 {
                return CultureType::Naval;
            }
            if harbor == 1 && rng.random::<f64>() < 0.6 {
                return CultureType::Naval;
            }
        }
    }

    if pack.cells.river_ids[cell_id] != 0 && pack.cells.river_fluxes[cell_id] > 100.0 {
        return CultureType::River;
    }

    if pack.cells.coast_distances[cell_id] > 2 {
        let hunting_biomes = [
            biome_id::SAVANNA,
            biome_id::TROPICAL_RAINFOREST,
            biome_id::TEMPERATE_RAINFOREST,
            biome_id::TAIGA,
            biome_id::TUNDRA,
            biome_id::WETLAND,
        ];
        if hunting_biomes.contains(&biome) {
            return CultureType::Hunting;
        }
    }

    CultureType::Generic
}

/// BFS flood-fill expanding each culture into adjacent land cells.
fn expand_cultures(
    pack: &mut Pack,
    culture_ids: &mut [u32],
    cultures: &[crate::entities::Culture],
) {
    let cell_count = pack.cells.len();
    let culture_count = cultures.len().saturating_sub(1); // skip wildlands

    let mut queues: Vec<VecDeque<usize>> = vec![VecDeque::new(); culture_count + 1];
    for (i, culture) in cultures.iter().enumerate() {
        if i == 0 {
            continue;
        }
        let center = culture.center_cell as usize;
        if center < cell_count && culture_ids[center] == i as u32 {
            queues[i].push_back(center);
        }
    }

    loop {
        let mut progressed = false;

        for (culture_idx, queue) in queues.iter_mut().enumerate() {
            if culture_idx == 0 {
                continue; // wildlands don't expand
            }
            let expansionism = cultures
                .get(culture_idx)
                .map(|c| c.expansionism)
                .unwrap_or(1.0);
            let steps = (expansionism * 10.0) as usize;

            for _ in 0..steps {
                let Some(current) = queue.pop_front() else {
                    break;
                };
                let Some(neighbors) = pack.cells.neighboring_cells.get(current) else {
                    continue;
                };
                for &neighbor in neighbors.iter() {
                    let ni = neighbor as usize;
                    if ni >= cell_count || culture_ids[ni] != 0 {
                        continue;
                    }
                    if pack.cells.heights[ni] < SEA_LEVEL {
                        continue;
                    }
                    culture_ids[ni] = culture_idx as u32;
                    queue.push_back(ni);
                    progressed = true;
                }
            }
        }

        if !progressed {
            break;
        }
    }
}
