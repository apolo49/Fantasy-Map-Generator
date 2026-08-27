//! CLI entry point: run generation, optionally print statistics.
//!
//! Flags:
//!   --stats       human-readable map summary after generation
//!   --json        machine-readable summary (implies --stats)
//!   --cells <n>   override coarse cell count
//!   --seed <hex>  64-char hex seed; omit for fresh entropy
//!   --window      open interactive window after generation

use fmg_core::app::App;

fn main() {
    pretty_env_logger::formatted_builder()
        .filter_level(log::LevelFilter::Info)
        .parse_env("RUST_LOG")
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut stats = false;
    let mut json = false;
    let mut window = false;
    let mut cells: Option<u32> = None;
    let mut seed: Option<[u8; 32]> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stats" => stats = true,
            "--json" => {
                json = true;
                stats = true;
            }
            "--window" => window = true,
            "--cells" => {
                i += 1;
                cells = args.get(i).and_then(|v| v.parse().ok());
            }
            "--seed" => {
                i += 1;
                match args.get(i).and_then(|v| parse_seed(v)) {
                    Some(bytes) => seed = Some(bytes),
                    None => {
                        eprintln!("--seed expects 64 hex chars");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("unknown flag: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let mut app = App::default();
    if let Some(n) = cells {
        app.with_desired_cells(n);
    }
    if let Some(bytes) = seed {
        app.with_seed(bytes);
    }
    app.generate();

    if window {
        fmg_ui::run(app);
        return;
    }

    if stats {
        let summary = summarize(&app);
        if json {
            println!("{summary}");
        } else {
            print_human(&summary);
        }
    }
}

/// Machine-readable one-object JSON summary of the generated map.
#[must_use]
pub fn summarize(app: &App) -> String {
    let pack = &app.state.pack;
    let land_cells = pack.cells.heights.iter().filter(|&&h| h >= 20).count();
    let total_rural: f64 = pack
        .cells
        .rural_population
        .iter()
        .map(|v| f64::from(*v))
        .sum();
    let urban_total: f64 = pack.states.iter().map(|s| s.urban_population).sum();
    let burg_count = pack.burgs.len().saturating_sub(1);

    let states_json: Vec<String> = pack
        .states
        .iter()
        .skip(1)
        .map(|s| {
            format!(
                r#"{{"name":{},"full":{},"form":{},"cells":{},"area":{:.0},"population":{:.0}}}"#,
                json_str(&s.name),
                json_str(&s.full_name),
                json_str(s.form),
                s.cells_count,
                s.area,
                s.rural_population + s.urban_population
            )
        })
        .collect();

    format!(
        r#"{{"gridCells":{},"packCells":{},"landCells":{},"landPercent":{:.1},"burgs":{},"ruralPopulation":{:.0},"urbanPopulation":{:.0},"cultures":{},"states":{},"provinces":{},"religions":{},"routes":{},"regiments":{},"markers":{},"zones":{},"statesDetailed":[{}]}}"#,
        app.state.grid.cells.len(),
        pack.cells.len(),
        land_cells,
        percent(land_cells, pack.cells.len()),
        burg_count,
        total_rural,
        urban_total,
        pack.cultures.len().saturating_sub(1),
        pack.states.len().saturating_sub(1),
        pack.provinces.len().saturating_sub(1),
        pack.religions.len().saturating_sub(1),
        pack.routes.len().saturating_sub(1),
        pack.military.len().saturating_sub(1),
        pack.markers.len().saturating_sub(1),
        pack.zones.len().saturating_sub(1),
        states_json.join(",")
    )
}

fn print_human(json: &str) {
    let value = json.trim_start_matches('{').trim_end_matches('}');
    for pair in value.split("\",\"") {
        let Some((key, val)) = pair.split_once("\":") else {
            continue;
        };
        let key = key.trim_matches('"').trim_start_matches('"');
        if key == "statesDetailed" {
            continue;
        }
        println!("{key:<18} {val}");
    }
}

fn json_str(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn percent(part: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        part as f64 * 100.0 / total as f64
    }
}

#[allow(clippy::chunks_exact_to_as_chunks)]
fn parse_seed(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0_u8; 32];
    for (slot, chunk) in out.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
        *slot = u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?;
    }
    Some(out)
}
