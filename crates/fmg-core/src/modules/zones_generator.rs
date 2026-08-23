//! Event-zone generation: war, unrest, and disaster overlays.
//!
//! Port of `zones-generator.js`. Each configured kind rolls a gaussian count,
//! picks an anchor cell from kind-specific candidate pools (state borders,
//! heresy lands, cities, volcanoes, highland roads, rivers, coastlines), then
//! grows a blob with the JS mixed shift/pop queue under a per-kind cell cap.
//! Zones are pure data (`kind`, `name`, member cells); hatched fills and
//! icons belong to the renderer.
//!
//! Anchor simplifications (documented): invasions use Enemy/Rival diplomacy
//! pairs as the ongoing-conflict proxy since campaign date ranges are not yet
//! tracked; proselytism/crusade anchor on organized/heresy religion areas.

use rand::Rng;
use rand::rngs::StdRng;

use crate::entities::{DiplomacyRelation, Zone};
use crate::pack::Pack;
use crate::utils::probability_utils::{chance, gauss_clamped, weighted_choice};

const SEA_LEVEL: u8 = 20;

/// Kind → expected count (JS `config` quantities).
const KIND_QUANTITIES: &[(&str, f64)] = &[
    ("Invasion", 2.0),
    ("Rebels", 1.5),
    ("Proselytism", 1.6),
    ("Crusade", 1.6),
    ("Disease", 1.4),
    ("Disaster", 1.0),
    ("Eruption", 1.0),
    ("Avalanche", 0.8),
    ("Fault", 1.0),
    ("Flood", 1.0),
    ("Tsunami", 1.0),
];

/// Blob size ranges per kind, in KIND_QUANTITIES order (JS `maxCells`).
const KIND_SIZES: &[(u32, u32)] = &[
    (5, 30),  // Invasion
    (10, 30), // Rebels
    (10, 30), // Proselytism
    (20, 40), // Crusade
    (5, 25),  // Disease
    (10, 30), // Disaster
    (3, 15),  // Eruption
    (3, 15),  // Avalanche
    (5, 30),  // Fault
    (5, 30),  // Flood
    (10, 30), // Tsunami
];

/// Generate all event zones; fills `pack.zones`.
///
/// # Arguments
///
/// * `pack` - Populated pack through markers stage
/// * `rng` - Deterministic RNG
pub fn generate_zones(pack: &mut Pack, rng: &mut StdRng) {
    let mut zones: Vec<Zone> = vec![Zone::default()];
    let mut used = vec![false; pack.cells.len()];

    for (kind_index, &(kind, expected)) in KIND_QUANTITIES.iter().enumerate() {
        let mut number = gauss_clamped(rng, expected, expected / 2.0, 0.0, 100.0, 0).floor() as i32;
        while number > 0 {
            number -= 1;
            if let Some((cells, name)) = spawn_zone(pack, kind_index, kind, &mut used, rng) {
                zones.push(Zone {
                    index: zones.len() as u32,
                    zone_kind: kind.to_string(),
                    name,
                    cells,
                });
            }
        }
    }

    pack.zones = zones;
    log::info!("zones generated: {}", pack.zones.len().saturating_sub(1));
}

/// Pick an anchor and grow one zone blob; returns None when no candidates.
fn spawn_zone(
    pack: &mut Pack,
    kind_index: usize,
    kind: &str,
    used: &mut [bool],
    rng: &mut StdRng,
) -> Option<(Vec<u32>, String)> {
    let n = pack.cells.len();
    let owned = |c: usize| pack.cells.state_ids[c] > 0;
    let land = |c: usize| pack.cells.heights[c] >= SEA_LEVEL;

    // Anchor selection per kind. Invasion reads ongoing wars (campaigns
    // without an end date), falling back to hostile diplomacy pairs.
    let invasion_conflicts: Vec<(u32, u32)> = if kind == "Invasion" {
        let mut conflicts: Vec<(u32, u32)> = Vec::new();
        for state in pack.states.iter().skip(1) {
            for campaign in &state.campaigns {
                if campaign.end.is_none()
                    && let (Some(attacker), Some(defender)) = (campaign.attacker, campaign.defender)
                {
                    conflicts.push((defender, attacker));
                }
            }
        }
        if conflicts.is_empty() {
            for state in pack.states.iter().skip(1) {
                for (other, relation) in &state.diplomacy {
                    if matches!(
                        relation,
                        DiplomacyRelation::Enemy | DiplomacyRelation::Rival
                    ) && *other > 0
                    {
                        conflicts.push((state.index, u32::try_from(*other).unwrap_or(0)));
                    }
                }
            }
        }
        conflicts
    } else {
        Vec::new()
    };

    let start: usize = match kind {
        "Invasion" => {
            if invasion_conflicts.is_empty() {
                return None;
            }
            let &(defender_id, attacker_id) =
                &invasion_conflicts[rng.random_range(0..invasion_conflicts.len())];
            used.iter()
                .enumerate()
                .find(|(c, is_used)| {
                    !(**is_used)
                        && owned(*c)
                        && pack.cells.state_ids[*c] as u32 == defender_id
                        && pack.cells.neighboring_cells[*c]
                            .iter()
                            .any(|&nb| pack.cells.state_ids[nb as usize] as u32 == attacker_id)
                })
                .map(|(c, _)| c)?
        }
        // Rebel province: state cells near a different state's border.
        "Rebels" => (0..n).find(|&c| {
            !used[c]
                && owned(c)
                && pack.cells.neighboring_cells[c]
                    .iter()
                    .any(|&nb| pack.cells.state_ids[nb as usize] != pack.cells.state_ids[c])
        })?,
        // Organized faith spreading into neighboring folk lands.
        "Proselytism" => (0..n).find(|&c| {
            !used[c]
                && land(c)
                && pack.cells.religion_ids[c] != 0
                && pack.cells.neighboring_cells[c]
                    .iter()
                    .any(|&nb| pack.cells.religion_ids[nb as usize] != pack.cells.religion_ids[c])
        })?,
        // Crusade targets heresy lands.
        "Crusade" => {
            let heresies: Vec<u32> = pack
                .religions
                .iter()
                .skip(1)
                .filter(|r| r.religion_type == "Heresy")
                .map(|r| r.index)
                .collect();
            (0..n).find(|&c| !used[c] && heresies.contains(&pack.cells.religion_ids[c]))?
        }
        // Disease/disaster erupt in settlements.
        "Disease" | "Disaster" => (1..pack.burgs.len())
            .map(|b| pack.burgs[b].cell as usize)
            .find(|&c| !used[c])?,
        // Eruption rings volcano-marked peaks.
        "Eruption" => (0..n).find(|&c| !used[c] && pack.cells.heights[c] >= 70)?,
        // Avalanches hit highland roads.
        "Avalanche" => (0..n).find(|&c| {
            !used[c]
                && pack.cells.heights[c] >= 50
                && pack.cells.road_flags.get(c).copied().unwrap_or(false)
        })?,
        // Fault lines run through elevated terrain.
        "Fault" => (0..n).find(|&c| !used[c] && pack.cells.heights[c] >= 70)?,
        // Floods strike large-river settlements.
        "Flood" => {
            let mut vals: Vec<f32> = pack
                .cells
                .river_fluxes
                .iter()
                .copied()
                .filter(|f| *f > 0.0)
                .collect();
            vals.sort_by(|a, b| b.total_cmp(a));
            let flux_threshold = vals.first().copied().unwrap_or(0.0);
            (0..n).find(|&c| {
                !used[c]
                    && pack.cells.heights[c] < 50
                    && pack.cells.river_ids[c] != 0
                    && pack.cells.river_fluxes[c] > flux_threshold
                    && pack.cells.burg_ids[c] != 0
            })?
        }
        // Tsunamis start at open-sea coastlines (not lakes).
        "Tsunami" => (0..n).find(|&c| {
            !used[c]
                && pack.cells.coast_distances[c] == crate::modules::features::WATER_COAST
                && !is_lake_cell(pack, c)
        })?,
        _ => return None,
    };

    used[start] = true;
    let max_cells = {
        let (lo, hi) = KIND_SIZES[kind_index];
        rng.random_range(lo..=hi)
    };

    // JS growth: mixed shift/pop frontier within the same constraint domain.
    let mut blob: Vec<usize> = vec![start];
    let mut queue = std::collections::VecDeque::from([start]);
    let allowed = |c: usize| -> bool {
        match kind {
            "Invasion" => owned(c),
            "Rebels" => owned(c),
            "Proselytism" => land(c),
            "Crusade" => true,
            "Disease" | "Disaster" => land(c),
            "Eruption" => pack.cells.heights[c] >= 60,
            "Avalanche" => pack.cells.heights[c] >= 40,
            "Fault" => pack.cells.heights[c] >= 55,
            "Flood" => pack.cells.heights[c] < 50,
            "Tsunami" => pack.cells.heights[c] < SEA_LEVEL,
            _ => false,
        }
    };

    while let Some(cell) = queue.pop_front() {
        blob.push(cell);
        if blob.len() >= max_cells as usize {
            break;
        }
        for &neighbor in &pack.cells.neighboring_cells[cell] {
            let nb = neighbor as usize;
            if used[nb] || !allowed(nb) {
                continue;
            }
            used[nb] = true;
            if chance(0.4, rng) {
                queue.push_front(nb);
            } else {
                queue.push_back(nb);
            }
        }
    }

    Some((
        blob.into_iter().map(|c| c as u32).collect(),
        zone_name(pack, kind, start, rng),
    ))
}

/// True when the cell belongs to a lake feature.
fn is_lake_cell(pack: &Pack, cell: usize) -> bool {
    let id = pack.cells.feature_ids[cell];
    pack.features
        .iter()
        .find(|f| f.index == id)
        .is_some_and(|f| f.kind == crate::modules::features::FeatureKind::Lake)
}

/// Weighted display names mirroring the JS subtype tables where present.
fn zone_name(pack: &Pack, kind: &str, anchor: usize, rng: &mut StdRng) -> String {
    let invasion_subtypes: &[(&str, u32)] = &[
        ("Invasion", 5),
        ("Occupation", 4),
        ("Conquest", 3),
        ("Incursion", 2),
        ("Intervention", 2),
        ("Assault", 1),
        ("Foray", 1),
        ("Raid", 1),
        ("Skirmishes", 1),
    ];

    let anchor_proper = || -> String {
        let burg_id = pack.cells.burg_ids[anchor];
        if burg_id != 0
            && let Some(burg) = pack.burgs.get(burg_id as usize)
        {
            return burg.name.clone();
        }
        let culture_id = pack.cells.culture_ids[anchor];
        pack.cultures
            .get(culture_id as usize)
            .map_or_else(|| kind.to_string(), |c| c.name.clone())
    };

    match kind {
        "Invasion" => format!(
            "{} {}",
            anchor_proper(),
            weighted_choice(rng, invasion_subtypes)
                .copied()
                .map_or("Invasion", |s| s)
        ),
        "Crusade" => format!("{kind} of {}", anchor_proper()),
        _ => anchor_proper() + " " + kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_have_sizes_and_quantities_aligned() {
        assert_eq!(KIND_QUANTITIES.len(), KIND_SIZES.len());
        for ((_, qty), (lo, hi)) in KIND_QUANTITIES.iter().zip(KIND_SIZES.iter()) {
            assert!(*qty > 0.0);
            assert!(lo <= hi);
        }
    }
}
