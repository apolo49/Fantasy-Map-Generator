//! Determinism harness (Milestone D5h).
//!
//! Runs the full pipeline twice on the same seed and asserts identical
//! FNV-1a digests over canonical data columns, then asserts that different
//! seeds diverge. The always-on tests run at a reduced cell count to stay
//! fast in debug builds; a full-scale check is available behind `--ignored`.

use fmg_core::app::App;

/// Per-section digests so failures pinpoint the diverging stage.
#[derive(Debug, PartialEq, Eq)]
struct Sections {
    grid_heights: u64,
    pack_heights: u64,
    biomes: u64,
    cultures: u64,
    states_map: u64,
    provinces_map: u64,
    religions_map: u64,
    burgs_map: u64,
    roads: u64,
    fluxes: u64,
    rivers: u64,
    routes: u64,
    burg_names: u64,
    state_names: u64,
    markers: u64,
    zones: u64,
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn sections(app: &App) -> Sections {
    let pack = &app.state.pack;
    let mut flux_bytes = Vec::new();
    for flux in &pack.cells.river_fluxes {
        flux_bytes.extend_from_slice(&flux.to_le_bytes());
    }
    let mut rivers_hash = 0_u64;
    for river in &pack.rivers {
        let mut buf = rivers_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(&river.index.to_le_bytes());
        buf.extend_from_slice(&river.mouth_cell.to_le_bytes());
        buf.extend_from_slice(river.discharge.to_le_bytes().as_slice());
        buf.extend_from_slice(river.name.as_bytes());
        rivers_hash = fnv(&buf);
    }
    let mut routes_hash = 0_u64;
    for route in &pack.routes {
        let mut buf = routes_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(&route.index.to_le_bytes());
        buf.push(route.kind as u8);
        for cell in &route.cell_path {
            buf.extend_from_slice(&cell.to_le_bytes());
        }
        routes_hash = fnv(&buf);
    }
    let mut burgs_hash = 0_u64;
    for burg in &pack.burgs {
        let mut buf = burgs_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(burg.name.as_bytes());
        buf.extend_from_slice(&burg.population.to_le_bytes());
        burgs_hash = fnv(&buf);
    }
    let mut states_hash = 0_u64;
    for state in &pack.states {
        let mut buf = states_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(state.full_name.as_bytes());
        states_hash = fnv(&buf);
    }
    let mut markers_hash = 0_u64;
    for marker in &pack.markers {
        let mut buf = markers_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(marker.marker_type.as_bytes());
        buf.extend_from_slice(&marker.cell.to_le_bytes());
        markers_hash = fnv(&buf);
    }
    let mut zones_hash = 0_u64;
    for zone in &pack.zones {
        let mut buf = zones_hash.to_le_bytes().to_vec();
        buf.extend_from_slice(zone.zone_kind.as_bytes());
        for cell in &zone.cells {
            buf.extend_from_slice(&cell.to_le_bytes());
        }
        zones_hash = fnv(&buf);
    }

    Sections {
        grid_heights: fnv(&app.state.grid.cells.heights),
        pack_heights: fnv(&pack.cells.heights),
        biomes: fnv(&pack.cells.biome_ids),
        cultures: fnv(&pack
            .cells
            .culture_ids
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()),
        states_map: fnv(&pack
            .cells
            .state_ids
            .iter()
            .map(|&s| (s as i32).to_le_bytes())
            .collect::<Vec<_>>()
            .concat()),
        provinces_map: fnv(&pack
            .cells
            .province_ids
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()),
        religions_map: fnv(&pack
            .cells
            .religion_ids
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()),
        burgs_map: fnv(&pack
            .cells
            .burg_ids
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect::<Vec<_>>()),
        roads: fnv(&pack
            .cells
            .road_flags
            .iter()
            .map(|&f| u8::from(f))
            .collect::<Vec<_>>()),
        fluxes: fnv(&flux_bytes),
        rivers: rivers_hash,
        routes: routes_hash,
        burg_names: burgs_hash,
        state_names: states_hash,
        markers: markers_hash,
        zones: zones_hash,
    }
}

fn digest(sections: &Sections) -> u64 {
    let bytes = format!(
        "{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}{:016x}",
        sections.grid_heights,
        sections.pack_heights,
        sections.biomes,
        sections.cultures,
        sections.states_map,
        sections.provinces_map,
        sections.religions_map,
        sections.burgs_map,
        sections.roads,
        sections.fluxes,
        sections.rivers,
        sections.routes,
        sections.burg_names,
        sections.state_names,
        sections.markers,
        sections.zones
    );
    fnv(bytes.as_bytes())
}

fn assert_same(first: &Sections, second: &Sections) {
    assert_eq!(first.grid_heights, second.grid_heights, "grid_heights");
    assert_eq!(first.pack_heights, second.pack_heights, "pack_heights");
    assert_eq!(first.biomes, second.biomes, "biomes");
    assert_eq!(first.cultures, second.cultures, "cultures");
    assert_eq!(first.states_map, second.states_map, "states_map");
    assert_eq!(first.provinces_map, second.provinces_map, "provinces_map");
    assert_eq!(first.religions_map, second.religions_map, "religions_map");
    assert_eq!(first.burgs_map, second.burgs_map, "burgs_map");
    assert_eq!(first.roads, second.roads, "roads");
    assert_eq!(first.fluxes, second.fluxes, "fluxes");
    assert_eq!(first.rivers, second.rivers, "rivers");
    assert_eq!(first.routes, second.routes, "routes");
    assert_eq!(first.burg_names, second.burg_names, "burg_names");
    assert_eq!(first.state_names, second.state_names, "state_names");
    assert_eq!(first.markers, second.markers, "markers");
    assert_eq!(first.zones, second.zones, "zones");
}

fn generated_app(seed: [u8; 32], cells: u32) -> App {
    let mut app = App::default();
    app.with_desired_cells(cells);
    app.with_seed(seed);
    app.generate();
    app
}

#[test]
fn same_seed_produces_identical_digest() {
    let cells = 4_000;
    assert_same(
        &sections(&generated_app([7_u8; 32], cells)),
        &sections(&generated_app([7_u8; 32], cells)),
    );
}

#[test]
fn different_seeds_diverge() {
    let cells = 4_000;
    let first = digest(&sections(&generated_app([1_u8; 32], cells)));
    let second = digest(&sections(&generated_app([2_u8; 32], cells)));
    assert_ne!(first, second, "distinct seeds must produce distinct maps");
}

#[test]
#[ignore = "full-scale determinism gate for Milestone D5"]
fn same_seed_identical_at_full_scale() {
    let first = digest(&sections(&generated_app([9_u8; 32], 100_000)));
    let second = digest(&sections(&generated_app([9_u8; 32], 100_000)));
    assert_eq!(first, second);
}
