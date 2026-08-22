//! Point-of-interest marker placement.
//!
//! Port of `markers-generator.js`. A rule table drives candidate selection
//! (`min` candidates required, one marker per `each` candidates) with random
//! extraction from each pool; cells claimed by an earlier marker become
//! occupied exactly like the JS `occupied[]` guard.
//!
//! Notes/legends and display glyphs are rendering/persistence concerns and
//! stay out of core; `Marker.icon` carries a stable key for the renderer's
//! glyph table instead of embedding unicode art.

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::Marker;
use crate::modules::biomes::BIOMES;
use crate::pack::Pack;

const SEA_LEVEL: u8 = 20;

/// Placement rules mirroring the JS default config table.
const RULES: &[(&str, u32, u32)] = &[
    ("volcanoes", 10, 500),
    ("hot-springs", 30, 1200),
    ("water-sources", 1, 1000),
    ("mines", 1, 15),
    ("bridges", 1, 5),
    ("inns", 1, 10),
    ("lighthouses", 1, 2),
    ("waterfalls", 1, 5),
    ("battlefields", 50, 700),
    ("dungeons", 30, 200),
    ("lake-monsters", 2, 10),
    ("sea-monsters", 50, 700),
    ("hill-monsters", 30, 600),
    ("sacred-mountains", 1, 5),
    ("sacred-forests", 30, 1000),
    ("sacred-pineries", 30, 800),
    ("sacred-palm-groves", 1, 100),
    ("brigands", 50, 100),
    ("pirates", 40, 300),
    ("statues", 80, 1200),
    ("ruins", 80, 1200),
    ("libraries", 10, 1200),
    ("circuses", 80, 1000),
    ("jousts", 5, 500),
    ("fairs", 50, 1000),
    ("canoes", 500, 2000),
    ("migration", 20, 1000),
    ("dances", 50, 1000),
    ("mirage", 10, 400),
    ("caves", 60, 1000),
    ("necropolises", 20, 1000),
    ("encounters", 10, 600),
];

/// JS quantity curve: nothing below `min` candidates, else ceil(n/each).
fn quantity(candidates: usize, min: u32, each: u32) -> usize {
    if candidates == 0 || (candidates as u64) < u64::from(min) {
        return 0;
    }
    let requested = ((candidates as f64) / f64::from(each)).ceil() as usize;
    requested.min(candidates)
}

/// Candidate cells for a rule, translating JS list functions to pack data.
/// `is_crossroad` approximates the JS route-link graph with road flags.
fn candidates_for(pack: &Pack, rule: &str) -> Vec<usize> {
    let n = pack.cells.len();
    let has_road = |c: usize| pack.cells.road_flags.get(c).copied().unwrap_or(false);
    let road_neighbors = |c: usize| {
        pack.cells.neighboring_cells[c]
            .iter()
            .filter(|&&nb| has_road(nb as usize))
            .count()
    };
    let mean_flux: f32 = {
        let fluxes: Vec<f32> = pack
            .cells
            .river_fluxes
            .iter()
            .copied()
            .filter(|f| *f > 0.0)
            .collect();
        if fluxes.is_empty() {
            0.0
        } else {
            fluxes.iter().sum::<f32>() / fluxes.len() as f32
        }
    };

    (0..n)
        .filter(|&c| match rule {
            "volcanoes" => pack.cells.heights[c] >= 70,
            "hot-springs" => pack.cells.heights[c] > 50 && pack.cells.culture_ids[c] != 0,
            "water-sources" => pack.cells.heights[c] > 30 && pack.cells.river_ids[c] != 0,
            "mines" => pack.cells.heights[c] > 47 && pack.cells.burg_ids[c] != 0,
            "bridges" => {
                pack.cells.burg_ids[c] != 0
                    && pack.cells.coast_distances[c] != crate::modules::features::LAND_COAST
                    && burg_population(pack, c) > 20.0
                    && pack.cells.river_ids[c] != 0
                    && pack.cells.river_fluxes[c] > mean_flux
            }
            // JS inns sit at road crossroads away from large settlements.
            "inns" => pack.cells.rural_population[c] > 5.0 && has_road(c) && road_neighbors(c) >= 3,
            "lighthouses" => {
                pack.cells.water_neighbor_counts[c] > 6
                    && pack.cells.neighboring_cells[c]
                        .iter()
                        .any(|&nb| pack.cells.heights[nb as usize] < SEA_LEVEL)
            }
            "waterfalls" => {
                pack.cells.river_ids[c] != 0
                    && pack.cells.heights[c] >= 50
                    && pack.cells.neighboring_cells[c].iter().any(|&nb| {
                        pack.cells.heights[nb as usize] < 40
                            && pack.cells.river_ids[nb as usize] != 0
                    })
            }
            "battlefields" => {
                pack.cells.state_ids[c] > 0
                    && pack.cells.rural_population[c] > 2.0
                    && (25..50).contains(&pack.cells.heights[c])
            }
            "dungeons" => {
                pack.cells.rural_population[c] > 0.0 && pack.cells.rural_population[c] < 3.0
            }
            "lake-monsters" => is_freshwater_lake_cell(pack, c),
            "sea-monsters" => {
                pack.cells.heights[c] < SEA_LEVEL && is_ocean_cell(pack, c) && has_road(c)
            }
            "hill-monsters" => pack.cells.heights[c] >= 50 && pack.cells.rural_population[c] > 0.0,
            "sacred-mountains" => {
                pack.cells.heights[c] >= 70
                    && pack.cells.neighboring_cells[c]
                        .iter()
                        .any(|&nb| pack.cells.culture_ids[nb as usize] != 0)
                    && pack.cells.neighboring_cells[c]
                        .iter()
                        .all(|&nb| pack.cells.heights[nb as usize] < 60)
            }
            "sacred-forests" => {
                pack.cells.culture_ids[c] != 0
                    && pack.cells.religion_ids[c] != 0
                    && matches!(pack.cells.biome_ids[c], 6 | 8)
            }
            "sacred-pineries" => {
                pack.cells.culture_ids[c] != 0
                    && pack.cells.religion_ids[c] != 0
                    && pack.cells.biome_ids[c] == 9
            }
            "sacred-palm-groves" => {
                pack.cells.culture_ids[c] != 0
                    && pack.cells.religion_ids[c] != 0
                    && pack.cells.biome_ids[c] == 1
                    && pack.cells.rural_population[c] > 1.0
            }
            "brigands" => pack.cells.culture_ids[c] != 0 && has_road(c),
            "pirates" => pack.cells.heights[c] < SEA_LEVEL && has_road(c),
            "statues" => {
                pack.cells.culture_ids[c] != 0
                    && pack.cells.burg_ids[c] != 0
                    && pack.cells.rural_population[c] > 10.0
            }
            "ruins" => pack.cells.culture_ids[c] != 0 && (20..60).contains(&pack.cells.heights[c]),
            "libraries" => {
                pack.cells.culture_ids[c] != 0 && pack.cells.heights[c] >= SEA_LEVEL && has_road(c)
            }
            "circuses" => pack.cells.burg_ids[c] != 0 && burg_population(pack, c) > 20.0,
            "jousts" => {
                pack.cells.burg_ids[c] != 0
                    && burg_population(pack, c) < 20.0
                    && burg_population(pack, c) > 5.0
            }
            "fairs" => pack.cells.burg_ids[c] != 0 && burg_population(pack, c) > 15.0,
            "canoes" => pack.cells.river_ids[c] != 0,
            "migration" => {
                pack.cells.heights[c] >= SEA_LEVEL && pack.cells.rural_population[c] <= 2.0
            }
            "dances" => pack.cells.heights[c] >= SEA_LEVEL && pack.cells.rural_population[c] > 2.0,
            "mirage" => pack.cells.biome_ids[c] == 1,
            "caves" => pack.cells.heights[c] >= 50 && pack.cells.rural_population[c] > 0.0,
            "necropolises" => {
                pack.cells.heights[c] >= SEA_LEVEL
                    && habitability_of(pack, c) > 0
                    && pack.cells.rural_population[c] <= 3.0
            }
            "encounters" => {
                pack.cells.heights[c] >= SEA_LEVEL && pack.cells.rural_population[c] > 1.0
            }
            _ => false,
        })
        .collect()
}

fn burg_population(pack: &Pack, cell: usize) -> f64 {
    pack.cells
        .burg_ids
        .get(cell)
        .filter(|&&b| b != 0)
        .and_then(|&b| pack.burgs.get(b as usize))
        .map_or(0.0, |burg| burg.population)
}

fn habitability_of(pack: &Pack, cell: usize) -> u8 {
    BIOMES
        .get(pack.cells.biome_ids[cell] as usize)
        .map_or(0, |b| b.habitability)
}

fn feature_at(pack: &Pack, cell: usize) -> Option<&crate::modules::features::Feature> {
    let id = pack.cells.feature_ids[cell];
    pack.features.iter().find(|f| f.index == id)
}

fn is_ocean_cell(pack: &Pack, cell: usize) -> bool {
    feature_at(pack, cell).is_some_and(|f| f.kind == crate::modules::features::FeatureKind::Ocean)
}

fn is_freshwater_lake_cell(pack: &Pack, cell: usize) -> bool {
    feature_at(pack, cell).is_some_and(|f| {
        f.kind == crate::modules::features::FeatureKind::Lake
            && f.group == Some(crate::modules::features::FeatureGroup::Freshwater)
    })
}

/// Place markers for every rule; fills `pack.markers`.
///
/// # Arguments
///
/// * `pack` - Fully populated pack through the military stage
/// * `rng` - Deterministic RNG (random candidate extraction)
pub fn generate_markers(pack: &mut Pack, rng: &mut StdRng) {
    let mut markers: Vec<Marker> = vec![Marker::default()];
    let mut occupied = vec![false; pack.cells.len()];

    for &(marker_type, min, each) in RULES {
        let candidates = candidates_for(pack, marker_type);
        let mut qty = quantity(candidates.len(), min, each);
        let mut pool = candidates;

        while qty > 0 && !pool.is_empty() {
            let index = rng.random_range(0..pool.len());
            let cell = pool.swap_remove(index);
            qty -= 1;
            if occupied[cell] {
                continue;
            }
            occupied[cell] = true;
            markers.push(Marker {
                index: markers.len() as u32,
                cell: cell as u32,
                marker_type: marker_type.to_string(),
                icon: marker_type.to_string(), // renderer keys glyphs off this
            });
        }
    }

    pack.markers = markers;
    log::info!(
        "markers generated: {}",
        pack.markers.len().saturating_sub(1)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantity_matches_js_curve() {
        assert_eq!(quantity(0, 10, 500), 0);
        assert_eq!(quantity(9, 10, 500), 0);
        assert_eq!(quantity(10, 10, 500), 1);
        assert_eq!(quantity(1500, 10, 500), 3);
        assert_eq!(quantity(600, 10, 500), 2);
    }
}
