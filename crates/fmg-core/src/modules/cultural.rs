//! Cultural layer: suitability ranking, cultures, burgs, states, and
//! everything downstream of the physical simulation.
//!
//! Each generator operates on `&mut Pack` + `&Grid` + `&mut StdRng`,
//! filling entity collections and cell columns in sequence.

use crate::modules::biomes::BIOMES;
use crate::pack::Pack;

/// Fill [`PackCells::suitability_scores`] and
/// [`PackCells::rural_population`] using biome habitability, river
/// flux, coastal bonuses, and elevation penalty.
///
/// Port of `main.js rankCells()`.
pub fn rank_cells(pack: &mut Pack) {
    let cell_count = pack.cells.len();
    pack.cells.suitability_scores = vec![0.0; cell_count];
    pack.cells.rural_population = vec![0.0; cell_count];

    // Per-cell id columns are owned by later stages; size them now so every
    // stage can index freely (JS allocates these up front in `pack`).
    ensure_column_len(&mut pack.cells.culture_ids, cell_count, 0);
    ensure_column_len(&mut pack.cells.burg_ids, cell_count, 0);
    ensure_column_len(&mut pack.cells.state_ids, cell_count, 0);
    ensure_column_len(&mut pack.cells.province_ids, cell_count, 0);
    ensure_column_len(&mut pack.cells.religion_ids, cell_count, 0);
    ensure_column_len(&mut pack.cells.road_flags, cell_count, false);

    // Flux normalization references (all f64 for consistent math).
    let flux_values: Vec<f64> = pack
        .cells
        .river_fluxes
        .iter()
        .map(|&f| f64::from(f))
        .filter(|&f| f > 0.0)
        .collect();
    let fl_mean = median(&flux_values);
    let fl_max = pack
        .cells
        .river_fluxes
        .iter()
        .map(|&f| f64::from(f))
        .fold(0.0_f64, f64::max)
        + pack
            .cells
            .confluence_fluxes
            .iter()
            .map(|&c| f64::from(c))
            .fold(0.0_f64, f64::max);

    let area_mean: f64 = if pack.cells.polygon_areas.is_empty() {
        1.0
    } else {
        pack.cells
            .polygon_areas
            .iter()
            .map(|&a| f64::from(a))
            .sum::<f64>()
            / pack.cells.polygon_areas.len() as f64
    };

    for cell_id in 0..cell_count {
        let height = pack.cells.heights[cell_id];
        if height < crate::pipeline::SEA_LEVEL {
            continue; // no population on water
        }

        let biome_id = pack.cells.biome_ids[cell_id] as usize;
        let Some(biome) = BIOMES.get(biome_id) else {
            continue;
        };
        let mut score = biome.habitability as f64;
        if score == 0.0 {
            continue; // uninhabitable biome
        }

        // Rivers and confluences are valued.
        if fl_mean > 0.0 && fl_max > fl_mean {
            let raw_flux = f64::from(pack.cells.river_fluxes[cell_id])
                + f64::from(pack.cells.confluence_fluxes[cell_id]);
            let normalized = ((raw_flux - fl_mean) / (fl_max - fl_mean)).clamp(0.0, 1.0);
            score += normalized * 250.0;
        }

        // Low elevation is valued.
        score -= (f64::from(height) - 50.0) / 5.0;

        // Coastal and water-adjacency bonuses.
        if pack.cells.coast_distances[cell_id] == crate::modules::features::LAND_COAST {
            if pack.cells.river_ids[cell_id] != 0 {
                score += 15.0; // estuary bonus
            }
            let haven_id = pack.cells.haven_cells[cell_id];
            if haven_id != 0 || !pack.cells.water_neighbor_counts.is_empty() {
                let haven_feature_id = pack
                    .cells
                    .feature_ids
                    .get(haven_id as usize)
                    .copied()
                    .unwrap_or(0);
                match pack.features.get(haven_feature_id).map(|f| f.kind) {
                    Some(crate::modules::features::FeatureKind::Lake) => {
                        score += 30.0; // simplified: freshwater unless group set
                    }
                    _ => {
                        score += 5.0; // ocean coast bonus
                        if pack.cells.water_neighbor_counts[cell_id] == 1 {
                            score += 20.0; // safe harbor bonus
                        }
                    }
                }
            }
        }

        let suitability = score / 5.0;
        pack.cells.suitability_scores[cell_id] = suitability as f32;

        // Rural population adjusted by cell area.
        let area = f64::from(*pack.cells.polygon_areas.get(cell_id).unwrap_or(&1));
        pack.cells.rural_population[cell_id] = if suitability > 0.0 {
            (suitability * area / area_mean.max(1.0)) as f32
        } else {
            0.0
        };
    }
}

/// Resize a per-cell column to `cell_count` when it was never allocated.
fn ensure_column_len<T: Clone>(column: &mut Vec<T>, cell_count: usize, default_value: T) {
    if column.len() != cell_count {
        *column = vec![default_value; cell_count];
    }
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}
