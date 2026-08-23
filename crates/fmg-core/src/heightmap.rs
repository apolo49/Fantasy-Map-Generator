use std::{collections::VecDeque, time::Instant, vec};

use delaunator::Point;
use log::{debug, info};
use rand::{Rng, rngs::StdRng};

use crate::{
    graph::Grid,
    utils::probability_utils::{chance, parse_range_spec},
};

/// Resolve a template range specification such as `"20-30"` or `"0.5"`.
///
/// Specifications originate from the static [`HEIGHTMAP_TEMPLATES`]
/// table, so a parse failure is an authoring bug: debug builds assert,
/// while release builds fall back to `0.0`, matching the JavaScript
/// behavior of logging and continuing.
fn resolve_range(spec: &str, rng: &mut StdRng) -> f64 {
    parse_range_spec(spec, rng).unwrap_or_else(|error| {
        debug_assert!(false, "invalid heightmap range spec {spec:?}: {error}");
        0.0
    })
}

/// One named heightmap recipe (JS `heightmapTemplates` entry).
pub struct HeightmapTemplate {
    /// Stable numeric identifier.
    pub id: u8,
    /// Display name, e.g. `"Continents"`.
    pub name: &'static str,
    /// Newline-separated step script, transcribed verbatim from
    /// `config/heightmap-templates.js`.
    pub template: &'static str,
    /// Relative likelihood of random selection.
    pub probability: u8,
}

/// Authoritative template set; single source of truth is
/// `config/heightmap-templates.js`.
const HEIGHTMAP_TEMPLATES: &[HeightmapTemplate] = &[
    HeightmapTemplate {
        id: 0,
        name: "Volcano",
        probability: 3,
        template: "Hill 1 90-100 44-56 40-60
            Multiply 0.8 50-100 0 0
            Range 1.5 30-55 45-55 40-60
            Smooth 3 0 0 0
            Hill 1.5 35-45 25-30 20-75
            Hill 1 35-55 75-80 25-75
            Hill 0.5 20-25 10-15 20-25
            Mask 3 0 0 0",
    },
    HeightmapTemplate {
        id: 1,
        name: "High Island",
        probability: 19,
        template: "Hill 1 90-100 65-75 47-53
            Add 7 all 0 0
            Hill 5-6 20-30 25-55 45-55
            Range 1 40-50 45-55 45-55
            Multiply 0.8 land 0 0
            Mask 3 0 0 0
            Smooth 2 0 0 0
            Trough 2-3 20-30 20-30 20-30
            Trough 2-3 20-30 60-80 70-80
            Hill 1 10-15 60-60 50-50
            Hill 1.5 13-16 15-20 20-75
            Range 1.5 30-40 15-85 30-40
            Range 1.5 30-40 15-85 60-70
            Pit 3-5 10-30 15-85 20-80",
    },
    HeightmapTemplate {
        id: 2,
        name: "Low Island",
        probability: 9,
        template: "Hill 1 90-99 60-80 45-55
            Hill 1-2 20-30 10-30 10-90
            Smooth 2 0 0 0
            Hill 6-7 25-35 20-70 30-70
            Range 1 40-50 45-55 45-55
            Trough 2-3 20-30 15-85 20-30
            Trough 2-3 20-30 15-85 70-80
            Hill 1.5 10-15 5-15 20-80
            Hill 1 10-15 85-95 70-80
            Pit 5-7 15-25 15-85 20-80
            Multiply 0.4 20-100 0 0
            Mask 4 0 0 0",
    },
    HeightmapTemplate {
        id: 3,
        name: "Continents",
        probability: 16,
        template: "Hill 1 80-85 60-80 40-60
            Hill 1 80-85 20-30 40-60
            Hill 6-7 15-30 25-75 15-85
            Multiply 0.6 land 0 0
            Hill 8-10 5-10 15-85 20-80
            Range 1-2 30-60 5-15 25-75
            Range 1-2 30-60 80-95 25-75
            Range 0-3 30-60 80-90 20-80
            Strait 2 vertical 0 0
            Strait 1 vertical 0 0
            Smooth 3 0 0 0
            Trough 3-4 15-20 15-85 20-80
            Trough 3-4 5-10 45-55 45-55
            Pit 3-4 10-20 15-85 20-80
            Mask 4 0 0 0",
    },
    HeightmapTemplate {
        id: 4,
        name: "Archipelago",
        probability: 18,
        template: "Add 11 all 0 0
            Range 2-3 40-60 20-80 20-80
            Hill 5 15-20 10-90 30-70
            Hill 2 10-15 10-30 20-80
            Hill 2 10-15 60-90 20-80
            Smooth 3 0 0 0
            Trough 10 20-30 5-95 5-95
            Strait 2 vertical 0 0
            Strait 2 horizontal 0 0",
    },
    HeightmapTemplate {
        id: 5,
        name: "Atoll",
        probability: 1,
        template: "Hill 1 75-80 50-60 45-55
            Hill 1.5 30-50 25-75 30-70
            Hill .5 30-50 25-35 30-70
            Smooth 1 0 0 0
            Multiply 0.2 25-100 0 0
            Hill 0.5 10-20 50-55 48-52",
    },
    HeightmapTemplate {
        id: 6,
        name: "Mediterranean",
        probability: 5,
        template: "Range 4-6 30-80 0-100 0-10
            Range 4-6 30-80 0-100 90-100
            Hill 6-8 30-50 10-90 0-5
            Hill 6-8 30-50 10-90 95-100
            Multiply 0.9 land 0 0
            Mask -2 0 0 0
            Smooth 1 0 0 0
            Hill 2-3 30-70 0-5 20-80
            Hill 2-3 30-70 95-100 20-80
            Trough 3-6 40-50 0-100 0-10
            Trough 3-6 40-50 0-100 90-100",
    },
    HeightmapTemplate {
        id: 7,
        name: "Peninsula",
        probability: 3,
        template: "Range 2-3 20-35 40-50 0-15
            Add 5 all 0 0
            Hill 1 90-100 10-90 0-5
            Add 13 all 0 0
            Hill 3-4 3-5 5-95 80-100
            Hill 1-2 3-5 5-95 40-60
            Trough 5-6 10-25 5-95 5-95
            Smooth 3 0 0 0
            Invert 0.4 both 0 0",
    },
    HeightmapTemplate {
        id: 8,
        name: "Pangea",
        probability: 5,
        template: "Hill 1-2 25-40 15-50 0-10
            Hill 1-2 5-40 50-85 0-10
            Hill 1-2 25-40 50-85 90-100
            Hill 1-2 5-40 15-50 90-100
            Hill 8-12 20-40 20-80 48-52
            Smooth 2 0 0 0
            Multiply 0.7 land 0 0
            Trough 3-4 25-35 5-95 10-20
            Trough 3-4 25-35 5-95 80-90
            Range 5-6 30-40 10-90 35-65",
    },
    HeightmapTemplate {
        id: 9,
        name: "Isthmus",
        probability: 2,
        template: "Hill 5-10 15-30 0-30 0-20
            Hill 5-10 15-30 10-50 20-40
            Hill 5-10 15-30 30-70 40-60
            Hill 5-10 15-30 50-90 60-80
            Hill 5-10 15-30 70-100 80-100
            Smooth 2 0 0 0
            Trough 4-8 15-30 0-30 0-20
            Trough 4-8 15-30 10-50 20-40
            Trough 4-8 15-30 30-70 40-60
            Trough 4-8 15-30 50-90 60-80
            Trough 4-8 15-30 70-100 80-100
            Invert 0.25 x 0 0",
    },
    HeightmapTemplate {
        id: 10,
        name: "Shattered",
        probability: 7,
        template: "Hill 8 35-40 15-85 30-70
            Trough 10-20 40-50 5-95 5-95
            Range 5-7 30-40 10-90 20-80
            Pit 12-20 30-40 15-85 20-80",
    },
    HeightmapTemplate {
        id: 11,
        name: "Taklamakan",
        probability: 1,
        template: "Hill 1-3 20-30 30-70 30-70
            Hill 2-4 60-85 0-5 0-100
            Hill 2-4 60-85 95-100 0-100
            Hill 3-4 60-85 20-80 0-5
            Hill 3-4 60-85 20-80 95-100
            Smooth 3 0 0 0",
    },
    HeightmapTemplate {
        id: 12,
        name: "Old World",
        probability: 8,
        template: "Range 3 70 15-85 20-80
            Hill 2-3 50-70 15-45 20-80
            Hill 2-3 50-70 65-85 20-80
            Hill 4-6 20-25 15-85 20-80
            Multiply 0.5 land 0 0
            Smooth 2 0 0 0
            Range 3-4 20-50 15-35 20-45
            Range 2-4 20-50 65-85 45-80
            Strait 3-7 vertical 0 0
            Trough 6-8 20-50 15-85 45-65
            Pit 5-6 20-30 10-90 10-90",
    },
    HeightmapTemplate {
        id: 13,
        name: "Fractious",
        probability: 3,
        template: "Hill 12-15 50-80 5-95 5-95
            Mask -1.5 0 0 0
            Mask 3 0 0 0
            Add -20 30-100 0 0
            Range 6-8 40-50 5-95 10-90",
    },
];

/// Look up a template by its URL-style identifier (`"continents"`...).
fn find_template(heightmap_id: &str) -> Option<&'static HeightmapTemplate> {
    HEIGHTMAP_TEMPLATES.iter().find(|t| {
        // JS keys are lowerCamelCase ids; match case-insensitively on the
        // de-spaced name so both "highIsland" and "High Island" resolve.
        t.name.to_lowercase().replace(' ', "") == heightmap_id.to_lowercase()
    })
}

/// Shared execution environment threaded through template step
/// functions, replacing long positional argument lists.
struct TemplateContext<'a> {
    graph_width: u32,
    graph_height: u32,
    grid: &'a Grid,
    rng: &'a mut StdRng,
    /// Reused visited-flags buffer (cleared per stroke) to avoid a fresh
    /// 100 KB allocation for every Range/Trough/Pit invocation.
    used_scratch: Vec<u8>,
    /// Reused BFS queue/ridge buffer (cleared per stroke).
    queue_scratch: Vec<usize>,
}

/// Per-cell elevations produced by a template run (`0..=100`).
#[derive(Default, Debug, Clone)]
pub struct Heightmap(Vec<u8>);

impl Heightmap {
    pub fn new(
        grid: &Grid,
        heightmap_id: &str,
        graph_width: u32,
        graph_height: u32,
        rng: &mut StdRng,
    ) -> Heightmap {
        let is_template: bool = find_template(heightmap_id).is_some();
        info!(
            "Heightmap::new: template '{heightmap_id}' (known_template={is_template}, {} grid cells)",
            grid.points.len()
        );
        let heights = if is_template {
            Self::from_template(grid, heightmap_id, graph_width, graph_height, rng)
        } else {
            // Self::from_precreated(grid, heightmap_id)
            vec![]
        };

        // clear_data();
        Heightmap(heights)
    }

    /// Consume the wrapper and yield the raw per-cell heights.
    #[must_use]
    pub fn into_heights(self) -> Vec<u8> {
        self.0
    }

    fn set_graph(grid: &Grid) -> (f64, f64, Vec<u8>, &[Point]) {
        let cells_desired = grid.cells_desired();
        let cells = &grid.cells;
        let points = &grid.points;
        let heights: Vec<u8> = if !cells.heights.is_empty() {
            debug!("Reusing {} existing heights", cells.heights.len());
            cells.heights.clone()
        } else {
            debug!("Starting from {} blank cells", points.len());
            vec![0; points.len()]
        };
        let blob_power = Self::get_blob_power(cells_desired);
        let line_power = Self::get_line_power(cells_desired);
        debug!("Powers for {cells_desired} cells: blob={blob_power} line={line_power}");
        (blob_power, line_power, heights, points)
    }

    fn from_template(
        grid: &Grid,
        heightmap_id: &str,
        graph_width: u32,
        graph_height: u32,
        rng: &mut StdRng,
    ) -> Vec<u8> {
        let Some(heightmap_template) = find_template(heightmap_id) else {
            debug!(
                "No heightmap template '{heightmap_id}'; blank map returned \
                 (precreated heightmaps arrive with save/load)"
            );
            return vec![];
        };
        let steps: Vec<&str> = heightmap_template.template.lines().collect();

        if steps.is_empty() {
            panic!(
                "Heightmap template: no steps. Template: {heightmap_id}. Steps: {:#?}",
                steps
            );
        }

        let (blob_power, line_power, mut heights, _points) = Self::set_graph(grid);
        let cell_count = heights.len();
        let mut context = TemplateContext {
            graph_width,
            graph_height,
            grid,
            rng,
            used_scratch: vec![0; cell_count],
            queue_scratch: Vec::with_capacity(cell_count),
        };

        info!(
            "Executing heightmap template '{heightmap_id}' with {} steps over {} cells",
            steps.len(),
            heights.len()
        );
        for (step_index, step) in steps.iter().enumerate() {
            let elements: Vec<String> = step
                .trim()
                .split(" ")
                .map(|s: &str| s.to_string())
                .collect();
            if elements.len() < 2 {
                panic!(
                    "Heightmap template: steps < 2. Template: {heightmap_id}. Step: {:#?}",
                    elements
                );
            }
            debug!(
                "Template step {}/{}: {}",
                step_index + 1,
                steps.len(),
                step.trim()
            );
            let step_start = Instant::now();
            Self::add_step(
                &elements,
                &mut heights,
                blob_power,
                line_power,
                &mut context,
            );
            let step_land = heights
                .iter()
                .filter(|&&h| h >= crate::modules::biomes::MIN_LAND_HEIGHT)
                .count();
            debug!(
                "Step '{}' done in {:.2?}; land {}/{} ({:.1}%)",
                elements[0],
                step_start.elapsed(),
                step_land,
                heights.len(),
                100.0 * step_land as f64 / heights.len() as f64
            );
        }

        heights
    }

    fn get_blob_power(cells_desired: u32) -> f64 {
        const BLOB_POWER_MAP: [(u32, f64); 13] = [
            (1000, 0.93),
            (2000, 0.95),
            (5000, 0.97),
            (10000, 0.98),
            (20000, 0.99),
            (30000, 0.991),
            (40000, 0.993),
            (50000, 0.994),
            (60000, 0.995),
            (70000, 0.9955),
            (80000, 0.996),
            (90000, 0.9964),
            (100000, 0.9973),
        ];
        BLOB_POWER_MAP
            .iter()
            .find(|(cells, _)| *cells == cells_desired)
            .map_or(0.98, |&(_, power)| power)
    }

    /// Line-power for range/trough/strait spreading, from the natural
    /// logarithm of the cell count. Preferred over the JS lookup table:
    /// it varies smoothly with cell count instead of stepping.
    fn get_line_power(cells_desired: u32) -> f64 {
        let line_power = 0.0353 * (f64::from(cells_desired)).ln() + 0.4905;
        if line_power < 1. { line_power } else { 0.95 }
    }

    fn add_step(
        elements: &[String],
        heights: &mut [u8],
        blob_power: f64,
        line_power: f64,
        context: &mut TemplateContext,
    ) {
        if elements[0] == "Hill" {
            return Self::add_hill(
                &elements[1],
                &elements[2],
                &elements[3],
                &elements[4],
                heights,
                blob_power,
                context,
            );
        };
        if elements[0] == "Pit" {
            return Self::add_pit(
                &elements[1],
                &elements[2],
                &elements[3],
                &elements[4],
                blob_power,
                heights,
                context,
            );
        };
        if elements[0] == "Range" {
            return Self::add_range(
                &elements[1],
                &elements[2],
                &elements[3],
                &elements[4],
                heights,
                line_power,
                context,
            );
        };
        if elements[0] == "Trough" {
            return Self::add_trough(
                &elements[1],
                &elements[2],
                &elements[3],
                &elements[4],
                line_power,
                heights,
                context,
            );
        };
        if elements[0] == "Strait" {
            return Self::add_strait(&elements[1], Some(&elements[2]), heights, context);
        };
        if elements[0] == "Mask" {
            return Self::mask(
                &elements[1],
                heights,
                context.grid,
                context.graph_width,
                context.graph_height,
            );
        };
        if elements[0] == "Invert" {
            return Self::invert(
                &elements[1],
                &elements[2],
                heights,
                context.grid,
                context.rng,
            );
        };
        if elements[0] == "Add" {
            return Self::modify(heights, &elements[2], &elements[1], "1");
        };
        if elements[0] == "Multiply" {
            return Self::modify(heights, &elements[2], "0", &elements[1]);
        };
        if elements[0] == "Smooth" {
            Self::smooth(&elements[1], heights, context.grid)
        }
    }

    fn add_hill(
        count: &str,
        height: &str,
        range_x: &str,
        range_y: &str,
        heights: &mut [u8],
        blob_power: f64,
        context: &mut TemplateContext,
    ) {
        let mut count_ = resolve_range(count, context.rng);

        while count_ > 0. {
            Self::add_one_hill(heights, blob_power, height, range_x, range_y, context);
            count_ -= 1.;
        }
    }

    fn add_one_hill(
        heights: &mut [u8],
        blob_power: f64,
        height: &str,
        range_x: &str,
        range_y: &str,
        context: &mut TemplateContext,
    ) {
        let mut change: Vec<u8> = vec![0; heights.len()];
        let mut limit = 0;
        let mut start;
        let h = resolve_range(height, context.rng).clamp(0., 100.);

        loop {
            let x = Self::get_point_in_range(range_x, context.graph_width, context.rng);
            let y = Self::get_point_in_range(range_y, context.graph_height, context.rng);
            start = context.grid.find_grid_cell(x, y);
            limit += 1;
            if !(heights[start] as f64 + h > 90. && limit < 50) {
                break;
            }
        }

        change[start] = h as u8;
        let mut queue = VecDeque::from_iter([start]);
        while !queue.is_empty() {
            let q = queue.pop_front().unwrap();

            for c in &context.grid.cells.neighboring_cells[q] {
                if *change.get(*c as usize).unwrap() != 0 {
                    continue;
                };
                change[*c as usize] = (f64::powf(change[q] as f64, blob_power)
                    * (context.rng.random::<f64>() * 0.2 + 0.9))
                    as u8;
                if change[*c as usize] > 1 {
                    queue.push_back(*c as usize)
                }
            }
        }

        let temp = heights
            .iter()
            .enumerate()
            .map(|(cell_id, &base_height)| base_height.saturating_add(change[cell_id]).min(100))
            .collect::<Vec<u8>>();
        heights.copy_from_slice(&temp);
    }

    fn get_point_in_range(range: &str, length: u32, rng: &mut StdRng) -> f64 {
        let range_vec = range
            .split("-")
            .map(|e| e.parse::<f64>().unwrap())
            .collect::<Vec<f64>>();
        let min = range_vec[0] / 100.;
        let max = if range_vec[1] / 100. == 0. {
            min
        } else {
            range_vec[1] / 100.
        };
        rng.random_range((min * length as f64)..=(max * length as f64))
    }

    fn add_pit(
        count_str: &str,
        height: &str,
        range_x: &str,
        range_y: &str,
        blob_power: f64,
        heights: &mut [u8],
        context: &mut TemplateContext,
    ) {
        let mut count = resolve_range(count_str, context.rng);
        while count > 0. {
            Self::add_one_pit(height, range_x, range_y, blob_power, heights, context);
            count -= 1.;
        }
    }

    fn add_one_pit(
        height: &str,
        range_x: &str,
        range_y: &str,
        blob_power: f64,
        heights: &mut [u8],
        context: &mut TemplateContext,
    ) {
        let used = &mut context.used_scratch;
        let mut limit = 0;
        let mut start;
        let mut h = resolve_range(height, context.rng).clamp(0., 100.);

        loop {
            let x = Self::get_point_in_range(range_x, context.graph_width, context.rng);
            let y = Self::get_point_in_range(range_y, context.graph_height, context.rng);
            start = context.grid.find_grid_cell(x, y);
            limit += 1;
            if !(heights[start] < 20 && limit < 50) {
                break;
            }
        }

        // FIFO via head index: `Vec::remove(0)` is O(n) per pop.
        let mut queue = vec![start];
        let mut head = 0usize;

        while head < queue.len() {
            let q = queue[head];
            head += 1;
            h = h.powf(blob_power) * (context.rng.random::<f64>() * 0.2 + 0.9);
            if h < 1. {
                return;
            }
            context.grid.cells.neighboring_cells[q]
                .iter()
                .for_each(|&c| {
                    if used[c as usize] != 0 {
                        return;
                    }
                    heights[c as usize] = (heights[c as usize] as f64
                        - h * (context.rng.random::<f64>() * 0.2 + 0.9))
                        .clamp(0., 100.) as u8;
                    used[c as usize] = 1;
                    queue.push(c as usize);
                });
        }
    }

    fn add_range(
        count: &str,
        height: &str,
        range_x: &str,
        range_y: &str,
        heights: &mut [u8],
        line_power: f64,
        context: &mut TemplateContext,
    ) {
        let mut count = resolve_range(count, context.rng);
        while count > 0. {
            Self::add_one_range(height, range_x, range_y, heights, line_power, context);
            count -= 1.;
        }
    }

    fn add_one_range(
        height: &str,
        range_x: &str,
        range_y: &str,
        heights: &mut [u8],
        line_power: f64,
        context: &mut TemplateContext,
    ) {
        let used = &mut context.used_scratch;
        used.fill(0);
        let mut h = resolve_range(height, context.rng).clamp(0.0, 100.0);
        let mut start_cell = 0usize;
        let mut end_cell = 0usize;

        if !range_x.is_empty() && !range_y.is_empty() {
            let start_x = Self::get_point_in_range(range_x, context.graph_width, context.rng);
            let start_y = Self::get_point_in_range(range_y, context.graph_height, context.rng);

            let mut limit = 0;

            let (end_x, end_y) = loop {
                let end_x = context.rng.random::<f64>() * context.graph_width as f64 * 0.8
                    + context.graph_width as f64 * 0.1;
                let end_y = context.rng.random::<f64>() * context.graph_height as f64 * 0.7
                    + context.graph_width as f64 * 0.15;

                let dist = (end_y - start_y).abs() + (end_x - start_x).abs();
                limit += 1;

                if !((dist < context.graph_width as f64 / 8.0
                    || dist > context.graph_width as f64 / 3.0)
                    && limit < 50)
                {
                    break (end_x, end_y);
                }
            };

            start_cell = context.grid.find_grid_cell(start_x, start_y);
            end_cell = context.grid.find_grid_cell(end_x, end_y);
        }

        // Use `range` itself as the BFS queue. The first `range_len` entries
        // are the original range and are retained for the final pass below.
        // The buffer lives on the context so successive strokes reuse it.
        let range = &mut context.queue_scratch;
        Self::get_range(start_cell, end_cell, used, context.grid, context.rng, range);

        let range_len = range.len();
        let mut frontier_start = 0usize;
        let mut frontier_end = range_len;
        let mut levels = 0usize;

        while frontier_start < frontier_end {
            for &cell in &range[frontier_start..frontier_end] {
                let value = heights[cell] as f64 + h * (context.rng.random::<f64>() * 0.3 + 0.85);

                heights[cell] = value.clamp(0.0, 100.0) as u8;
            }

            levels += 1;

            h = h.powf(line_power) - 1.0;
            if h < 2.0 {
                break;
            }

            let next_frontier_start = frontier_end;

            // Appending to `range` replaces the old `queue.push(...)`
            // without requiring another Vec or any cloning.
            for index in frontier_start..frontier_end {
                let cell = range[index];

                for &neighbor in &context.grid.cells.neighboring_cells[cell] {
                    let neighbor = neighbor as usize;

                    if used[neighbor] == 0 {
                        range.push(neighbor);
                        used[neighbor] = 1;
                    }
                }
            }

            frontier_start = next_frontier_start;
            frontier_end = range.len();
        }

        for (d, &current) in range[..range_len].iter().enumerate() {
            if d % 6 != 0 {
                continue;
            }

            let mut cur = current;

            for _ in 0..levels {
                let min = *context.grid.cells.neighboring_cells[cur]
                    .iter()
                    .min_by_key(|&&neighbor| heights[neighbor as usize])
                    .unwrap() as usize;

                heights[min] = heights[cur]
                    .saturating_mul(2)
                    .saturating_add(heights[min])
                    .saturating_div(3);

                cur = min;
            }
        }
    }

    fn get_range(
        start: usize,
        end: usize,
        used: &mut [u8],
        grid: &Grid,
        rng: &mut StdRng,
        range: &mut Vec<usize>,
    ) {
        debug!("Range pathfinding from cell {start} to cell {end}");
        range.clear();
        let mut current = start;
        let points = &grid.points;
        range.push(current);
        used[current] = 1;

        while current != end {
            let mut min = f64::MAX;
            grid.cells.neighboring_cells[current].iter().for_each(|&e| {
                if used[e as usize] != 0 {
                    return;
                };
                let mut diff = (points[end].x - points[e as usize].x).powf(2.)
                    + (points[end].y - points[e as usize].y).powf(2.);
                if rng.random::<f64>() > 0.85 {
                    diff /= 2.;
                }
                if diff < min {
                    min = diff;
                    current = e as usize;
                }
            });
            if min == f64::MAX {
                debug!(
                    "Range pathfinding stalled after {} cells (no unused neighbors)",
                    range.len()
                );
                return;
            }
            range.push(current);
            used[current] = 1;
        }
        debug!("Range path found: {} cells", range.len());
    }

    fn add_trough(
        count_str: &str,
        height: &str,
        range_x: &str,
        range_y: &str,
        line_power: f64,
        heights: &mut [u8],
        context: &mut TemplateContext,
    ) {
        let mut count = resolve_range(count_str, context.rng);
        while count > 0. {
            Self::add_one_trough(height, range_x, range_y, line_power, heights, context);
            count -= 1.
        }
    }

    fn add_one_trough(
        height: &str,
        range_x: &str,
        range_y: &str,
        line_power: f64,
        heights: &mut [u8],
        context: &mut TemplateContext,
    ) {
        let used = &mut context.used_scratch;
        used.fill(0);
        let mut h = resolve_range(height, context.rng).clamp(0.0, 100.0);
        let mut start_cell = 0usize;
        let mut end_cell = 0usize;

        if !range_x.is_empty() && !range_y.is_empty() {
            let mut limit = 0;
            let (start_x, start_y) = loop {
                let start_x = Self::get_point_in_range(range_x, context.graph_width, context.rng);
                let start_y = Self::get_point_in_range(range_y, context.graph_height, context.rng);

                start_cell = context.grid.find_grid_cell(start_x, start_y);
                limit += 1;

                // Locate the start on open water before drawing onward.
                if !(heights[start_cell] < 20 && limit < 50) {
                    break (start_x, start_y);
                }
            };

            limit = 0;

            let (end_x, end_y) = loop {
                let end_x = context.rng.random::<f64>() * context.graph_width as f64 * 0.8
                    + context.graph_width as f64 * 0.1;
                let end_y = context.rng.random::<f64>() * context.graph_height as f64 * 0.7
                    + context.graph_height as f64 * 0.15;

                let dist = (end_y - start_y).abs() + (end_x - start_x).abs();
                limit += 1;

                if !((dist < context.graph_width as f64 / 8.0
                    || dist > context.graph_width as f64 / 2.0)
                    && limit < 50)
                {
                    break (end_x, end_y);
                }
            };

            end_cell = context.grid.find_grid_cell(end_x, end_y);
        }

        // Use `range` itself as the BFS queue. Each level occupies a
        // contiguous section of the vector. Buffer reused across strokes.
        let range = &mut context.queue_scratch;
        Self::get_range(start_cell, end_cell, used, context.grid, context.rng, range);

        let mut frontier_start = 0usize;
        let mut frontier_end = range.len();

        while frontier_start < frontier_end {
            for &cell in &range[frontier_start..frontier_end] {
                heights[cell] = (heights[cell] as f64
                    - h * (context.rng.random::<f64>() * 0.3 + 0.85))
                    .clamp(0.0, 100.0) as u8;
            }

            h = h.powf(line_power - 1.0);
            if h < 2.0 {
                break;
            }

            let next_frontier_start = frontier_end;

            for index in frontier_start..frontier_end {
                let cell = range[index];

                for &neighbor in &context.grid.cells.neighboring_cells[cell] {
                    let neighbor = neighbor as usize;

                    if used[neighbor] == 0 {
                        range.push(neighbor);
                        used[neighbor] = 1;
                    }
                }
            }

            frontier_start = next_frontier_start;
            frontier_end = range.len();
        }
    }

    fn add_strait(
        width_: &str,
        direction: Option<&str>,
        heights: &mut [u8],
        context: &mut TemplateContext,
    ) {
        let dir = direction.unwrap_or("vertical");
        let mut width = resolve_range(width_, context.rng).min(context.grid.cells_x() as f64 / 3.0);

        if width < 1.0 && chance(width, context.rng) {
            return;
        }

        let used = &mut context.used_scratch;
        used.fill(0);
        let vert = dir == "vertical";

        let start_x = if vert {
            (context.rng.random::<f64>() * context.graph_width as f64 * 0.4
                + context.graph_width as f64 * 0.3)
                .floor()
        } else {
            5.0
        };

        let start_y = if vert {
            5.0
        } else {
            (context.rng.random::<f64>() * context.graph_height as f64 * 0.4
                + context.graph_height as f64 * 0.3)
                .floor()
        };

        let end_x = if vert {
            (context.graph_width as f64 - start_x - context.graph_width as f64 * 0.1
                + context.rng.random::<f64>() * context.graph_width as f64 * 0.2)
                .floor()
        } else {
            context.graph_width as f64 - 5.0
        };

        let end_y = if vert {
            context.graph_height as f64 - 5.0
        } else {
            (context.graph_height as f64 - start_y - context.graph_height as f64 * 0.1
                + context.rng.random::<f64>() * context.graph_height as f64 * 0.2)
                .floor()
        };

        let start = context.grid.find_grid_cell(start_x, start_y);
        let end = context.grid.find_grid_cell(end_x, end_y);

        let range = &mut context.queue_scratch;
        Self::get_range(start, end, used, context.grid, context.rng, range);

        // Reuse this allocation for the next frontier instead of cloning it.
        let mut query = Vec::with_capacity(range.len());

        let step = 0.1 / width;

        while width > 0.0 {
            let exp = 0.9 - step * width;

            query.clear();

            for &cell in range.iter() {
                for &neighbor in &context.grid.cells.neighboring_cells[cell] {
                    let neighbor = neighbor as usize;

                    if used[neighbor] != 0 {
                        continue;
                    }

                    used[neighbor] = 1;
                    query.push(neighbor);

                    heights[neighbor] = heights[neighbor].pow(exp as u32);

                    if heights[neighbor] > 100 {
                        heights[neighbor] = 5;
                    }
                }
            }

            // Swap the vectors instead of cloning `query` into `range`.
            std::mem::swap(range, &mut query);

            width -= 1.0;
        }
    }

    fn mask(
        power_text: &str,
        heights: &mut [u8],
        grid: &Grid,
        graph_width: u32,
        graph_height: u32,
    ) {
        // Powers may be fractional and negative (e.g. fractious uses
        // "Mask -1.5"): magnitude sets falloff strength, sign inverts it.
        let power: f64 = power_text.parse().expect("Mask power must be a number");
        let falloff_ratio = if power == 0.0 { 1.0 } else { power.abs() };
        let width = f64::from(graph_width);
        let height = f64::from(graph_height);
        heights.copy_from_slice(
            heights
                .iter()
                .zip(grid.points.iter())
                .map(|(&h, point)| {
                    // Continuous normalized coordinates: 0 is the map
                    // center, ±1 the edges; distance therefore falls off
                    // as a smooth gradient, not a binary in/out test.
                    let nx = 2.0 * point.x / width - 1.0;
                    let ny = 2.0 * point.y / height - 1.0;
                    let mut distance = (1.0 - nx * nx) * (1.0 - ny * ny);
                    if power < 0.0 {
                        distance = 1.0 - distance;
                    }
                    let masked = f64::from(h) * distance;
                    ((f64::from(h) * (falloff_ratio - 1.0) + masked) / falloff_ratio)
                        .clamp(0.0, 100.0) as u8
                })
                .collect::<Vec<u8>>()
                .as_slice(),
        );
    }

    fn invert(count: &str, axes: &str, heights: &mut [u8], grid: &Grid, rng: &mut StdRng) {
        if !chance(
            count
                .parse()
                .expect("Invert template count must be a plain number"),
            rng,
        ) {
            return;
        }
        let invert_x = axes != "y";
        let invert_y = axes != "x";
        let cells_x = grid.cells_x();
        let cells_y = grid.cells_y();

        heights.copy_from_slice(
            heights
                .iter()
                .enumerate()
                .map(|(i, _h)| {
                    let x = i as u32 % cells_x;
                    let y = i as u32 / cells_x;

                    let nx = if invert_x { cells_x - x - 1 } else { x };
                    let ny = if invert_y { cells_y - y - 1 } else { y };
                    let inverted_i = nx + ny * cells_x;
                    heights[inverted_i as usize]
                })
                .collect::<Vec<u8>>()
                .as_ref(),
        );
    }

    fn modify(heights: &mut [u8], range: &str, add: &str, mult: &str) {
        let add_value: f64 = add
            .parse()
            .unwrap_or_else(|_| panic!("Unable to parse {:?}", add));
        let mult_value: f64 = mult
            .parse()
            .unwrap_or_else(|_| panic!("Unable to parse {:?}", mult));
        let (min, max): (f64, f64) = if range == "land" {
            (20.0, 100.0)
        } else if range == "all" {
            (0.0, 100.0)
        } else {
            let bounds: Vec<f64> = range
                .split("-")
                .map(|e| e.parse().expect("Modify range must hold two numbers"))
                .collect();
            (bounds[0], bounds[1])
        };
        // "land"-scoped operations rescale around sea level (20) so land
        // never dips below it; see the JavaScript `modify` helper.
        let is_land = min == 20.0;
        heights.clone_from_slice(
            heights
                .iter()
                .map(|&h| {
                    let mut value = f64::from(h);
                    if !(min..=max).contains(&value) {
                        return h;
                    }

                    if add_value != 0.0 {
                        value = if is_land {
                            (value + add_value).max(20.0)
                        } else {
                            value + add_value
                        };
                    }
                    if mult_value != 1.0 {
                        // Land multiplication compresses toward sea level:
                        // (h - 20) * mult + 20, exactly as the JS original.
                        value = if is_land {
                            (value - 20.0) * mult_value + 20.0
                        } else {
                            value * mult_value
                        };
                    }
                    value.clamp(0.0, 100.0) as u8
                })
                .collect::<Vec<u8>>()
                .as_slice(),
        );
    }

    fn smooth(range_str: &str, heights: &mut [u8], grid: &Grid) {
        let add = 0;
        let range: u8 = range_str
            .parse()
            .expect("Smooth range must be a plain number");

        heights.clone_from_slice(
            heights
                .iter()
                .enumerate()
                .map(|(i, &h)| {
                    let mut a = vec![h as u16];
                    grid.cells.neighboring_cells[i]
                        .iter()
                        .for_each(|&c| a.push(heights[c as usize] as u16));
                    if range == 1 {
                        return (a.iter().sum::<u16>() / (a.len() as u16)) as u8 + add;
                    }
                    (((h * (range - 1))
                        .saturating_add((a.iter().sum::<u16>() / (a.len() as u16)) as u8 + add))
                        / range)
                        .clamp(0, 100)
                })
                .collect::<Vec<u8>>()
                .as_ref(),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    const WIDTH: u32 = 400;
    const HEIGHT: u32 = 300;
    const SEA_LEVEL: u8 = 20;

    fn template_heights(template: &str, seed: [u8; 32]) -> Vec<u8> {
        let mut rng = StdRng::from_seed(seed);
        let grid = Grid::new(2000, &mut rng, seed, WIDTH, HEIGHT);
        Heightmap::new(&grid, template, WIDTH, HEIGHT, &mut rng).into_heights()
    }

    fn land_fraction(heights: &[u8]) -> f64 {
        let land_cells = heights.iter().filter(|&&h| h >= SEA_LEVEL).count();
        land_cells as f64 / heights.len() as f64
    }

    #[test]
    fn continents_yields_plausible_land_fraction() {
        // The JavaScript generator lands roughly 25-60% for continents;
        // a broken mask/multiply shows up as near-total land coverage.
        let fraction = land_fraction(&template_heights("continents", [5; 32]));
        assert!(
            (0.20..=0.65).contains(&fraction),
            "continents land fraction {fraction:.2} outside plausible band"
        );
    }

    #[test]
    fn archipelago_stays_predominantly_ocean() {
        let fraction = land_fraction(&template_heights("archipelago", [6; 32]));
        assert!(fraction < 0.45, "archipelago land fraction {fraction:.2}");
        assert!(fraction > 0.02, "archipelago produced no islands");
    }

    #[test]
    fn pangea_is_land_dominated() {
        let fraction = land_fraction(&template_heights("pangea", [7; 32]));
        assert!(fraction > 0.35, "pangea land fraction {fraction:.2}");
        assert!(fraction < 0.85, "pangea left no usable ocean");
    }

    fn continents_heights(seed: [u8; 32]) -> (Grid, Vec<u8>) {
        let mut rng = StdRng::from_seed(seed);
        let grid = Grid::new(500, &mut rng, seed, WIDTH, HEIGHT);
        let heights = Heightmap::new(&grid, "continents", WIDTH, HEIGHT, &mut rng).into_heights();
        (grid, heights)
    }

    #[test]
    fn generated_heights_cover_every_cell_within_range() {
        let (grid, heights) = continents_heights([3; 32]);
        assert_eq!(heights.len(), grid.points.len());
        assert!(heights.iter().all(|&h| h <= 100));
    }

    #[test]
    fn continents_template_produces_land_and_sea() {
        const SEA_LEVEL: u8 = 20;
        let (_, heights) = continents_heights([5; 32]);
        let land_count = heights.iter().filter(|&&h| h >= SEA_LEVEL).count();
        assert!(
            land_count > 0,
            "a continents map with no land is implausible"
        );
        assert!(
            land_count < heights.len(),
            "a continents map fully covered by land is implausible"
        );
    }

    #[test]
    fn same_seed_yields_identical_heights() {
        let (_, first) = continents_heights([9; 32]);
        let (_, second) = continents_heights([9; 32]);
        assert_eq!(first, second);
    }

    #[test]
    fn range_specs_resolve_across_template_syntax() {
        let mut rng = StdRng::from_seed([13; 32]);
        for _ in 0..100 {
            // Whole-number and fractional-probability forms.
            assert!((2.0..=4.0).contains(&resolve_range("2-4", &mut rng)));
            assert_eq!(resolve_range("1.5", &mut rng) % 1.0, 0.0);
        }
    }
}
