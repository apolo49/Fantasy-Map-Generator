# Options Reference

Two structs in `crates/fmg-core/src/options.rs`.

## GenerationOptions (pipeline knobs)

| Field | Type | Default | Effect / consumers |
|---|---|---|---|
| lake_elevation_limit | u8 | — | `detect_close_lakes` merge threshold |
| height_exponent | f64 | — | climate/terrain height curve |
| edge_policy | EdgePolicy | — | wrap_x + pole cells; grid triangulation & distance math |
| calendar | WorldCalendar | Earth-like | orbital parameters for climate seasonality |
| culture_count | u32 | 12 | cultures_generator center count |
| state_count | u32 | 15 | place_capitals count |
| size_variety | f64 | 4.0 | expansionism spread for cultures & states |
| provinces_ratio | f64 | 20.0 | province density: growth budget ×√ratio, burgs-per-province share |
| religions_number | u32 | 6 | organized/cult/heresy core count |
| burgs_auto | bool | true | towns = candidates/5 vs fixed formula |
| depression_resolution_steps | u32 | 250 | river depression solver effort |

## Options (world/UI knobs, JS dialog equivalents)

| Field | Default | JS source |
|---|---|---|
| era / era_short | — | options dialog era label |
| military_unit_types | Vec<String> | custom unit rosters (roster data lands with UI milestone) |
| pin_notes | bool | notes rendering toggle |
| show_burg_preview | bool | editor preview |
| state_label_mode | String | label style |
| equator/north_pole/south_pole_temperature_celsius | i8 set | temperature band definition feeding climate |
| village_max_population | u16 | burg classification threshold |
| calendar_year | u32 | date formatting for campaigns/notes |

`Options::graph_dimensions()` returns the historical default canvas
(1509×1326) used until window management exists.
