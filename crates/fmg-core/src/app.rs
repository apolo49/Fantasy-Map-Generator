//! Top-level generation orchestration (mirrors `main.js generate()`).
//!
//! The commented pipeline below is the porting roadmap: each step is
//! uncommented as its module lands, keeping the binary runnable at all
//! times.

use std::time::Instant;

use log::{debug, info};
use rand::SeedableRng;
use rand::rngs::StdRng;

use crate::{
    graph::Grid,
    heightmap::Heightmap,
    options::{GenerationOptions, Options},
    utils::probability_utils::{generate_seed_bytes, seed_display_string},
};

/// Owns the full state of one generated map and drives the pipeline.
pub struct App {
    /// Seed, grid, and other cross-step state.
    pub state: AppState,
    /// Display-level settings (temperatures, era labels).
    pub options: Options,
    /// Generation knobs mirroring the JS dialog defaults.
    pub generation: GenerationOptions,
    /// Shared name generator for cultural stages.
    pub cultural_names: crate::modules::names::NameGenerator,
    /// Deterministic entropy source for the whole pipeline.
    rng: StdRng,
}

/// Mutable generation state shared by pipeline steps.
#[derive(Default, Clone)]
pub struct AppState {
    /// Entropy the current map was seeded with; `[0; 32]` until set.
    seed: [u8; 32],
    /// Requested coarse cell count.
    desired_cell_count: u32,
    /// Coarse generation grid.
    pub grid: Grid,
    /// Refined pack graph (built by regraph + downstream passes).
    pub pack: crate::pack::Pack,
    /// Globe frame for the current map (zero until climate passes run).
    pub map_coordinates: crate::pipeline::MapCoordinates,
}

impl Default for App {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            options: Options::default(),
            generation: GenerationOptions::default(),
            cultural_names: crate::modules::names::NameGenerator::new(),
            // All-zero seed keeps the default app deterministic until
            // an explicit randomization is requested.
            rng: StdRng::from_seed([0; 32]),
        }
    }
}

impl App {
    /// Deep-clone the current app (submap tests/tooling).
    #[must_use]
    pub fn clone_app(&self) -> Self {
        Self {
            state: self.state.clone(),
            options: self.options.clone(),
            generation: self.generation.clone(),
            cultural_names: crate::modules::names::NameGenerator::new(),
            rng: StdRng::from_seed(self.state.seed),
        }
    }

    /// Resample a submap crop from the CURRENT map into `state`.
    ///
    /// Terrain and climate are sampled from the parent pack; cultures,
    /// states, religions, provinces, burgs, military and markers are ported
    /// by identity; routes and zones regenerate. The parent seed is reused.
    pub fn generate_submap(&mut self, rect: crate::modules::submap::SubmapRect) {
        let parent_grid = self.state.grid.clone();
        let parent_pack = self.state.pack.clone();
        let edge_policy = self.generation.edge_policy;
        let options = crate::modules::submap::SubmapOptions {
            lake_elevation_limit: self.generation.lake_elevation_limit,
            height_exponent: self.generation.height_exponent,
        };
        info!(
            "SUBMAP: resampling crop at ({:.0},{:.0}) x{:.2}",
            rect.x0, rect.y0, rect.scale
        );
        let started = Instant::now();
        let (grid, pack) = crate::modules::submap::build_submap(
            &parent_grid,
            &parent_pack,
            &rect,
            self.state.seed,
            edge_policy,
            options,
            &self.generation,
            &mut self.rng,
        );
        self.state.grid = grid;
        self.state.pack = pack;
        info!("SUBMAP done in {:.2?}", started.elapsed());
    }

    /// Fix an explicit map seed before [`App::generate`].
    ///
    /// An all-zero seed keeps the sentinel meaning "randomize"; pass any
    /// other value to make runs reproducible (used by tests and tooling).
    pub fn with_seed(&mut self, seed: [u8; 32]) -> &mut Self {
        self.set_seed(seed);
        self
    }

    /// Override the requested coarse cell count for the next run.
    ///
    /// `0` restores the 100k default applied by [`App::generate`].
    pub fn with_desired_cells(&mut self, desired_cell_count: u32) -> &mut Self {
        self.state.set_desired_cell_count(desired_cell_count);
        self
    }

    /// Adopt a precreated seed or roll fresh entropy for one.
    ///
    /// An all-zero `precreated_seed` is the sentinel for "randomize";
    /// anything else is used verbatim. Either way the RNG is reseeded
    /// so subsequent draws follow from the chosen map seed.
    fn set_seed(&mut self, precreated_seed: [u8; 32]) {
        self.state.seed = if precreated_seed == [0; 32] {
            info!("Seed sentinel detected; drawing fresh entropy");
            generate_seed_bytes()
        } else {
            info!("Using caller-provided seed");
            precreated_seed
        };
        self.rng = StdRng::from_seed(self.state.seed);
        let display_seed = seed_display_string(&self.state.seed);
        info!("Map Seed: {display_seed}");
    }

    /// Run the full generation pipeline end to end.
    pub fn generate(&mut self) {
        let pipeline_start = Instant::now();
        info!("Map generation started");

        // Respect an explicit `with_seed`; sentinel [0;32] rolls fresh entropy.
        if self.state.seed == [0; 32] {
            self.set_seed([0; 32]);
        }
        let [graph_width, graph_height] = Options::graph_dimensions();
        debug!(
            "Graph canvas: {graph_width}x{graph_height} ({} cells)",
            graph_width * graph_height
        );

        // Honor an explicit override (tests/tooling); default to 100k.
        if self.state.desired_cell_count() == 0 {
            self.state.set_desired_cell_count(100_000);
        }
        info!(
            "Building coarse grid for {} desired cells...",
            self.state.desired_cell_count()
        );
        let grid_start = Instant::now();
        self.state.grid = Grid::with_edge_policy(
            self.state.desired_cell_count(),
            &mut self.rng,
            self.state.seed,
            graph_width,
            graph_height,
            self.generation.edge_policy,
        );
        info!(
            "Coarse grid ready in {:.2?}: {} points, lattice {}x{}",
            grid_start.elapsed(),
            self.state.grid.points.len(),
            self.state.grid.cells_x(),
            self.state.grid.cells_y()
        );

        const HEIGHTMAP_TEMPLATE_ID: &str = "continents";
        info!("Generating heightmap '{HEIGHTMAP_TEMPLATE_ID}'...");
        let heightmap_start = Instant::now();
        let heights = Heightmap::new(
            &self.state.grid,
            HEIGHTMAP_TEMPLATE_ID,
            graph_width,
            graph_height,
            &mut self.rng,
        );
        let heights = heights.into_heights();
        self.state.grid.cells.heights = heights;

        let cell_total = self.state.grid.cells.len();
        let land_cells = self
            .state
            .grid
            .cells
            .heights
            .iter()
            .filter(|&&elevation| elevation >= 20)
            .count();
        info!(
            "Heightmap ready in {:.2?}: {land_cells}/{cell_total} cells are land ({:.1}%)",
            heightmap_start.elapsed(),
            100.0 * land_cells as f64 / cell_total.max(1) as f64
        );

        crate::modules::features::markup_grid(&mut self.state.grid);
        let feature_count = self.state.grid.features.len();
        info!("Grid markup found {feature_count} features");

        crate::pipeline::add_lakes_in_deep_depressions(
            &mut self.state.grid,
            self.generation.lake_elevation_limit,
        );
        crate::pipeline::open_near_sea_lakes(&mut self.state.grid, HEIGHTMAP_TEMPLATE_ID);

        let framing = crate::pipeline::define_map_size(
            &self.state.grid,
            HEIGHTMAP_TEMPLATE_ID,
            &mut self.rng,
        );
        let coordinates =
            crate::pipeline::calculate_map_coordinates(&framing, graph_width, graph_height);
        debug!(
            "Map framing: size {}% lat {}% lon {}%",
            framing.size_percent, framing.latitude_percent, framing.longitude_percent
        );
        info!(
            "Map coordinates: lat [{:.1}, {:.1}] lon [{:.1}, {:.1}]",
            coordinates.latitude_south,
            coordinates.latitude_north,
            coordinates.longitude_west,
            coordinates.longitude_east
        );

        crate::climate::simulate(
            &mut self.state.grid,
            &coordinates,
            &self.options,
            &self.generation.calendar,
            self.generation.height_exponent,
            graph_width,
            graph_height,
        );
        self.state.map_coordinates = coordinates;

        let started_pack = std::time::Instant::now();
        self.state.pack = crate::modules::regraph::regraph(&self.state.grid);
        crate::modules::markup_pack::markup_pack(
            &mut self.state.pack,
            self.generation.edge_policy.wrap_x,
            graph_width,
            graph_height,
        );
        crate::modules::lakes::assign_lake_heights(&mut self.state.pack);
        let working_heights: Vec<f32> = self
            .state
            .pack
            .cells
            .heights
            .iter()
            .map(|&h| f32::from(h))
            .collect();
        crate::modules::lakes::detect_close_lakes(
            &mut self.state.pack,
            &working_heights,
            self.generation.lake_elevation_limit,
        );
        let _lake_out_cells = crate::modules::lakes::define_climate_data(
            &mut self.state.pack,
            &self.state.grid,
            &working_heights,
            self.generation.height_exponent,
        );
        crate::modules::river_generator::generate_rivers(
            &mut self.state.pack,
            &self.state.grid,
            &self.generation,
            true,
        );
        crate::modules::biomes::assign_biomes(&mut self.state.pack, &self.state.grid);
        info!(
            "Pack ready in {:.2?}: {} cells, {} rivers",
            started_pack.elapsed(),
            self.state.pack.cells.len(),
            self.state.pack.rivers.len()
        );

        // -- Cultural layer: rank, cultures, burgs/states (JS pipeline order) --
        let started_cultural = std::time::Instant::now();
        crate::modules::cultural::rank_cells(&mut self.state.pack);
        crate::modules::cultures_generator::generate_cultures(
            &mut self.state.pack,
            &self.state.grid,
            &self.generation,
            &mut self.rng,
        );
        crate::modules::burgs_and_states::generate_burgs_and_states(
            &mut self.state.pack,
            &self.state.grid,
            &self.generation,
            &mut self.rng,
            self.options.calendar_year,
            &mut self.cultural_names,
        );

        crate::modules::routes_generator::generate_routes(&mut self.state.pack, &self.state.grid);

        let mut religion_names = crate::modules::names::NameGenerator::new();
        crate::modules::religions_generator::generate_religions(
            &mut self.state.pack,
            &self.state.grid,
            &self.generation,
            &mut self.rng,
            &mut religion_names,
        );

        crate::modules::burgs_and_states::define_state_forms(&mut self.state.pack, &mut self.rng);

        let mut name_generator = crate::modules::names::NameGenerator::new();
        crate::modules::provinces_generator::generate_provinces(
            &mut self.state.pack,
            &self.generation,
            &mut self.rng,
            &mut name_generator,
        );

        crate::modules::burgs_and_states::define_burg_features(&mut self.state.pack, &mut self.rng);

        let mut naming_names = crate::modules::names::NameGenerator::new();
        crate::modules::naming::specify_rivers(
            &mut self.state.pack,
            &mut naming_names,
            &mut self.rng,
        );
        crate::modules::naming::name_lakes(&mut self.state.pack, &mut naming_names, &mut self.rng);

        let roster = if self.options.military_unit_types.is_empty() {
            crate::modules::military_generator::default_roster()
        } else {
            self.options.military_unit_types.clone()
        };
        crate::modules::military_generator::generate_military(
            &mut self.state.pack,
            &roster,
            &mut self.rng,
        );
        crate::modules::markers_generator::generate_markers(&mut self.state.pack, &mut self.rng);
        crate::modules::zones_generator::generate_zones(&mut self.state.pack, &mut self.rng);

        // Notes on an isolated child stream: geometry digest unaffected.
        let map_seed = self.state.seed;
        crate::modules::notes::generate_notes(&mut self.state.pack, map_seed);

        info!(
            "Cultural layer done in {:.2?}: {} cultures, {} states, {} burgs, {} provinces",
            started_cultural.elapsed(),
            self.state.pack.cultures.len().saturating_sub(1),
            self.state.pack.states.len().saturating_sub(1),
            self.state.pack.burgs.len().saturating_sub(1),
            self.state.pack.provinces.len().saturating_sub(1),
        );

        // Rivers.specify();
        // Features.specify();

        // Military.generate();
        // Markers.generate();
        // Zones.generate();

        // draw_scale_bar();
        // Names.get_map_name();

        info!(
            "Map generation finished in {:.2?}",
            pipeline_start.elapsed()
        );
    }
}

impl AppState {
    /// Requested coarse cell count.
    #[must_use]
    pub fn desired_cell_count(&self) -> u32 {
        self.desired_cell_count
    }

    /// Set the requested coarse cell count.
    pub fn set_desired_cell_count(&mut self, desired_cell_count: u32) {
        if desired_cell_count > 1_000_000 {
            info!(
                "Requested cell count {desired_cell_count} exceeds 1,000,000; capping to 1,000,000"
            );
            self.desired_cell_count = 1_000_000;
            return;
        }
        self.desired_cell_count = desired_cell_count;
    }

    /// Entropy the current map was seeded with.
    #[must_use]
    pub fn seed(&self) -> [u8; 32] {
        self.seed
    }
}
