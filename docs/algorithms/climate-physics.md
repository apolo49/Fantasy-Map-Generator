# Climate Physics

Source: `climate/` — our physics upgrade replacing JS single-value columns.
No JS parity target; calibration targets Earth patterns instead.

## Calendar (`calendar.rs`)

`WorldCalendar` exposes orbital parameters: axial tilt, rotation period,
year length, month count. Earth defaults. Everything downstream reads month
phase from here, enabling alien-world seasonality.

## Insolation (`solar.rs`)

- Declination: Cooper sinusoid approximation (known ~1° equinox sag)
- Daily top-of-atmosphere insolation: Duffie–Beckman formula from declination +
  latitude

## Circulation (`circulation.rs`)

Three-cell meridional model:

- **ITCZ**: thermal-equator anchor (tight) with wide seasonal swing for the
  rain band position
- **Trade winds** / **westerlies** / **polar easterlies** derive from belt
  position relative to the thermal equator
- Meridional flow direction feeds the humidity lane walks

## Humidity & precipitation (`humidity.rs`)

- Lane walks: deterministic wind lanes traverse the graph carrying vapour
- Saturation via Magnus–Tetens from temperature
- Oropheric cooling 0.08 °C per height unit → condensation over terrain
- Convective Gaussian core added at the ITCZ (this term fixed the global
  dryness bug: 10–20 mm/yr → 350–1100 mm/yr by latitude)

## Classification (`classification.rs`)

- Holdridge life zones: PET = **1.65 × Σ(positive monthly temps)** — the
  58.93×BT misfire that classified the Amazon arid was fixed here
- Köppen codes as secondary signal; ecotone margins blend transitions

## Downstream contract

```rust
annual_mean_temperature_celsius(&grid.climate, g)
annual_precipitation_mm(&grid.climate, g)   // mean-monthly adapter, JS prec scale
```

Mean-monthly scale matches JS expectations (~10–200) so ported constants
(habitability thresholds, passage costs, marker rules) behave comparably.
