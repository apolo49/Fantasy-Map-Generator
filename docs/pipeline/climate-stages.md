# Climate Stages (4)

`climate::simulate(grid, coordinates, options, calendar, height_exponent,
graph_width, graph_height)` replaces JS's single-value `temp`/`prec` columns
with a monthly physics model (our upgrade, not a port — ADR documented in
HANDOFF "Milestone A+").

## Sub-modules

| Module | Responsibility |
|---|---|
| `calendar.rs` | WorldCalendar: tilt/rotation/months configurable for alien worlds |
| `solar.rs` | Cooper declination + Duffie–Beckman daily insolation |
| `circulation.rs` | Three-cell model: ITCZ rain band (wide seasonal swing), thermal equator anchor, Hadley/Ferrel/Polar meridional flow |
| `humidity.rs` | Deterministic lane walks carry vapour; Magnus–Tetens saturation; orographic cooling 0.08 °C/unit; ITCZ convective Gaussian core |
| `classification.rs` | Holdridge life zones (PET = 1.65×ΣT⁺), Köppen codes, ecotone margins |

## Outputs

Monthly fields per grid cell: temperature, precipitation, plus derived
annual aggregates used everywhere:

- `climate::annual_mean_temperature_celsius(&grid.climate, g)`
- `climate::annual_precipitation_mm(&grid.climate, g)`

Precipitation scale matches JS `prec` (~10–200 mean-monthly) via the
mean-monthly adapter (ADR-4). Global totals were calibrated by adding the
convective base-rainfall term (see HANDOFF calibration notes).

## Known limitations

- Sinusoid declination sags ~1° at equinoxes (Cooper approximation)
- Pattern-correct but somewhat dry vs Earth overall; tuning constants noted
  in HANDOFF calibration table
