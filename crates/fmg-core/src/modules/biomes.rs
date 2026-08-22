//! Biome assignment: Holdridge-driven with Köppen and FMG fallbacks.
//!
//! Port of `modules/biomes.js` with the layered classification from
//! the Phase-1 climate module. Assignment priority:
//!
//! 1. Hard overrides — water cells are Marine, extreme cold is Glacier,
//!    and the topographic wetland rule applies.
//! 2. **Holdridge** life zone (primary, from our monthly climate).
//! 3. **Köppen** group (fallback for Holdridge gaps).
//! 4. **FMG matrix** (ultimate floor, guaranteed total coverage).
//!
//! Decoupling note: JS `biomesData` rows also carry hex colours and
//! icon densities; those live outside core (see Phase-3 renderer).

use crate::climate::Climate;
use crate::climate::classification::{
    HumidityProvince, LatitudinalRegion, holdridge_zone, koppen_code,
};
use crate::graph::Grid;
use crate::pack::Pack;

/// Minimum height value that counts as land when scanning biomes.
pub const MIN_LAND_HEIGHT: u8 = 20;

/// Biome ids matching the JS `biomesData.i` ordering.
pub mod biome_id {
    /// Open water below sea level.
    pub const MARINE: u8 = 0;
    /// Hot desert (tropical/subtropical arid).
    pub const HOT_DESERT: u8 = 1;
    /// Cold desert (continental/polar arid).
    pub const COLD_DESERT: u8 = 2;
    /// Tropical/subtropical savanna.
    pub const SAVANNA: u8 = 3;
    /// Temperate grassland/steppe.
    pub const GRASSLAND: u8 = 4;
    /// Tropical seasonal forest.
    pub const TROPICAL_SEASONAL_FOREST: u8 = 5;
    /// Temperate deciduous forest.
    pub const TEMPERATE_DECIDUOUS_FOREST: u8 = 6;
    /// Tropical rainforest.
    pub const TROPICAL_RAINFOREST: u8 = 7;
    /// Temperate rainforest.
    pub const TEMPERATE_RAINFOREST: u8 = 8;
    /// Boreal coniferous forest.
    pub const TAIGA: u8 = 9;
    /// Polar/alpine tundra.
    pub const TUNDRA: u8 = 10;
    /// Permanent ice.
    pub const GLACIER: u8 = 11;
    /// Waterlogged lowland.
    pub const WETLAND: u8 = 12;
}

/// One biome's simulation economics (JS `biomesData` minus rendering).
#[derive(Debug, Clone)]
pub struct Biome {
    /// Display name, e.g. `"Tropical Rainforest"`.
    pub name: &'static str,
    /// Habitability rating in `0..=100` driving rural population.
    pub habitability: u8,
    /// Army movement cost across the biome.
    pub movement_cost: u16,
}

/// The full biome table indexed by id (JS `getDefault()` data minus
/// render-only colour/icon columns).
pub const BIOMES: &[Biome] = &[
    Biome {
        name: "Marine",
        habitability: 0,
        movement_cost: 10,
    },
    Biome {
        name: "Hot desert",
        habitability: 4,
        movement_cost: 200,
    },
    Biome {
        name: "Cold desert",
        habitability: 10,
        movement_cost: 150,
    },
    Biome {
        name: "Savanna",
        habitability: 22,
        movement_cost: 60,
    },
    Biome {
        name: "Grassland",
        habitability: 30,
        movement_cost: 50,
    },
    Biome {
        name: "Tropical seasonal forest",
        habitability: 50,
        movement_cost: 70,
    },
    Biome {
        name: "Temperate deciduous forest",
        habitability: 100,
        movement_cost: 70,
    },
    Biome {
        name: "Tropical rainforest",
        habitability: 80,
        movement_cost: 80,
    },
    Biome {
        name: "Temperate rainforest",
        habitability: 90,
        movement_cost: 90,
    },
    Biome {
        name: "Taiga",
        habitability: 12,
        movement_cost: 200,
    },
    Biome {
        name: "Tundra",
        habitability: 4,
        movement_cost: 1000,
    },
    Biome {
        name: "Glacier",
        habitability: 0,
        movement_cost: 5000,
    },
    Biome {
        name: "Wetland",
        habitability: 12,
        movement_cost: 150,
    },
];

/// FMG matrix fallback (5 moisture bands × 26 temperature bands),
/// transcribed verbatim from `modules/biomes.js`.
const BIOME_MATRIX: [[u8; 26]; 5] = [
    // Row 0: very dry
    [
        1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 10,
    ],
    // Row 1: dry
    [
        3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 9, 9, 9, 9, 10, 10, 10,
    ],
    // Row 2: moderate
    [
        5, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 9, 9, 9, 9, 9, 10, 10, 10,
    ],
    // Row 3: wet
    [
        5, 6, 6, 6, 6, 6, 6, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 9, 10, 10, 10,
    ],
    // Row 4: very wet
    [
        7, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 9, 9, 9, 9, 9, 9, 9, 10, 10,
    ],
];

/// Assign a biome id using the layered priority chain.
///
/// # Arguments
///
/// * `height` - Cell elevation in `0..=100`
/// * `temperature` - Annual-mean surface temperature in degrees C
/// * `moisture` - Climate-derived moisture metric (`prec + river bonus`)
/// * `has_river` - Whether a river flows through this cell
/// * `climate` - Monthly fields for Holdridge/Köppen lookups
/// * `cell_index` - Position inside the climate field
#[must_use]
pub fn assign_biome(
    height: u8,
    temperature: f64,
    moisture: f64,
    has_river: bool,
    climate: &Climate,
    cell_index: usize,
) -> u8 {
    use biome_id::*;

    // Marine: all water cells unconditionally.
    if height < MIN_LAND_HEIGHT {
        return MARINE;
    }

    // Glacier: too cold for any vegetation.
    if temperature < -5.0 {
        return GLACIER;
    }

    // Wetland: topographic rule (near coast + wet, or mid-elevation + wet).
    if is_wetland(moisture, temperature, height) {
        return WETLAND;
    }

    // Hot desert override: too hot and dry even for Holdridge savanna.
    if temperature >= 25.0 && !has_river && moisture < 8.0 {
        return HOT_DESERT;
    }

    // Layered classification.
    if let Some(biome) = holdridge_to_biome(climate, cell_index) {
        return biome;
    }
    let koppen = koppen_code(climate, cell_index);
    if let Some(biome) = koppen_to_biome(&koppen.as_code()) {
        return biome;
    }
    fmg_matrix_fallback(moisture, temperature)
}

/// Map a Holdridge life zone to a biome id, or `None` for ambiguous
/// corners that the Köppen fallback resolves better.
fn holdridge_to_biome(climate: &Climate, cell_index: usize) -> Option<u8> {
    use HumidityProvince as HP;
    use LatitudinalRegion as LR;
    use biome_id::*;

    let (zone, _, _) = holdridge_zone(climate, cell_index);
    let province = zone.province;
    Some(match zone.region {
        LR::Tropical => match province {
            HP::Perhumid | HP::Humid => TROPICAL_RAINFOREST,
            HP::Moist => TROPICAL_SEASONAL_FOREST,
            HP::Dry | HP::Semiarid | HP::Arid | HP::Perarid => SAVANNA,
        },
        LR::WarmTemperate => match province {
            HP::Perhumid | HP::Humid => TEMPERATE_RAINFOREST,
            HP::Moist => TEMPERATE_DECIDUOUS_FOREST,
            HP::Dry => GRASSLAND,
            HP::Semiarid | HP::Arid => {
                // Hot vs cold desert needs the Köppen h/k distinction.
                return None;
            }
            HP::Perarid => {
                return None;
            }
        },
        LR::CoolTemperate => match province {
            HP::Perhumid | HP::Humid | HP::Moist => TEMPERATE_DECIDUOUS_FOREST,
            HP::Dry | HP::Semiarid => GRASSLAND,
            HP::Arid | HP::Perarid => COLD_DESERT,
        },
        LR::Boreal => match province {
            HP::Perhumid | HP::Humid | HP::Moist | HP::Dry => TAIGA,
            HP::Semiarid | HP::Arid | HP::Perarid => TUNDRA,
        },
        LR::Alpine | LR::Polar => match province {
            HP::Perhumid | HP::Humid | HP::Moist => TUNDRA,
            _ => return None, // dry polar: Köppen decides tundra vs desert
        },
    })
}

/// Map a Köppen code string to a biome id.
fn koppen_to_biome(code: &str) -> Option<u8> {
    use biome_id::*;
    let mut chars = code.chars();
    let group = chars.next()?;
    let second = chars.next();
    Some(match group {
        'A' => match second {
            Some('f') | Some('m') => TROPICAL_RAINFOREST,
            _ => SAVANNA,
        },
        'B' => {
            let hot = code.contains('h');
            let desert = code.contains('W');
            if desert {
                if hot { HOT_DESERT } else { COLD_DESERT }
            } else if hot {
                SAVANNA
            } else {
                GRASSLAND
            }
        }
        'C' => match second {
            Some('s') | Some('w') => TEMPERATE_DECIDUOUS_FOREST,
            _ => TEMPERATE_RAINFOREST,
        },
        'D' => match second {
            Some('s') | Some('w') => TAIGA,
            _ => TAIGA,
        },
        'E' => TUNDRA,
        _ => return None,
    })
}

/// FMG matrix lookup as the guaranteed-total floor.
fn fmg_matrix_fallback(moisture: f64, temperature: f64) -> u8 {
    let moisture_band = ((moisture / 5.0).floor() as usize).min(4);
    let temperature_band = ((20.0 - temperature).floor().max(0.0) as usize).min(25);
    BIOME_MATRIX[moisture_band][temperature_band]
}

/// Wetland detection (port of `isWetland`).
fn is_wetland(moisture: f64, temperature: f64, height: u8) -> bool {
    if temperature <= -2.0 {
        return false;
    }
    if moisture > 40.0 && height < 25 {
        return true; // near coast
    }
    if moisture > 24.0 && height > 24 && height < 60 {
        return true; // off coast
    }
    false
}

/// Compute per-cell moisture from precipitation, river presence, and
/// neighbor smoothing (port of `calculateMoisture`).
#[must_use]
pub fn calculate_moisture(pack: &Pack, grid: &Grid, cell_id: usize) -> f64 {
    use crate::pipeline::SEA_LEVEL;

    let heights = &pack.cells.heights;
    if heights[cell_id] < SEA_LEVEL {
        return 0.0;
    }

    let grid_ref = pack.cells.grid_cell_indices[cell_id] as usize;
    let mut moisture = crate::climate::annual_precipitation_mm(&grid.climate, grid_ref);

    if pack.cells.river_ids[cell_id] != 0 {
        moisture += (f64::from(pack.cells.river_fluxes[cell_id]) / 10.0).max(2.0);
    }

    let mut neighbor_moistures = vec![moisture];
    for &neighbor_id in &pack.cells.neighboring_cells[cell_id] {
        let neighbor = neighbor_id as usize;
        if heights[neighbor] >= SEA_LEVEL {
            let n_grid_ref = pack.cells.grid_cell_indices[neighbor] as usize;
            neighbor_moistures.push(crate::climate::annual_precipitation_mm(
                &grid.climate,
                n_grid_ref,
            ));
        }
    }
    let mean = neighbor_moistures.iter().sum::<f64>() / neighbor_moistures.len() as f64;
    crate::utils::number_utils::round_to(4.0 + mean, 0)
}

/// Assign biome ids to every pack cell using the layered classifier.
pub fn assign_biomes(pack: &mut Pack, grid: &Grid) {
    let cell_count = pack.cells.len();
    let mut biome_ids = vec![0_u8; cell_count];
    for (cell_id, biome_slot) in biome_ids.iter_mut().enumerate() {
        let temperature = f64::from(crate::climate::annual_mean_temperature_celsius(
            &grid.climate,
            pack.cells.grid_cell_indices[cell_id] as usize,
        ));
        let moisture = calculate_moisture(pack, grid, cell_id);
        let grid_ref = pack.cells.grid_cell_indices[cell_id] as usize;
        let has_river = pack.cells.river_ids[cell_id] != 0;
        *biome_slot = assign_biome(
            pack.cells.heights[cell_id],
            temperature,
            moisture,
            has_river,
            &grid.climate,
            grid_ref,
        );
    }
    pack.cells.biome_ids = biome_ids;
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_table_has_thirteen_entries_with_matching_names() {
        assert_eq!(BIOMES.len(), 13);
        assert_eq!(BIOMES[0].name, "Marine");
        assert_eq!(BIOMES[7].name, "Tropical rainforest");
        assert_eq!(BIOMES[11].name, "Glacier");
        // Marine and Glacier are uninhabitable.
        assert_eq!(BIOMES[0].habitability, 0);
        assert_eq!(BIOMES[11].habitability, 0);
    }

    #[test]
    fn matrix_fallback_produces_desert_in_dry_hot() {
        let id = fmg_matrix_fallback(3.0, 28.0);
        assert_eq!(id, biome_id::HOT_DESERT);
        // Extreme cold degrades to tundra even when dry.
        let cold_id = fmg_matrix_fallback(3.0, -8.0);
        assert!(
            matches!(
                cold_id,
                biome_id::COLD_DESERT | biome_id::TAIGA | biome_id::TUNDRA
            ),
            "cold dry got {cold_id}"
        );
    }

    #[test]
    fn wetland_rule_matches_javascript_thresholds() {
        assert!(is_wetland(41.0, 10.0, 20)); // near coast + wet
        assert!(is_wetland(25.0, 10.0, 30)); // off coast + moderate
        assert!(!is_wetland(10.0, 10.0, 30)); // dry
        assert!(!is_wetland(50.0, -5.0, 10)); // frozen
    }
}
