# Entities Reference

All in `crates/fmg-core/src/entities.rs`. Every entity Vec reserves index 0
as an inert default ("none"); real ids start at 1.

## Culture
`index` · `name` · `base` (name-base index) · `culture_type: CultureType` ·
`expansionism` · `center_cell` · `origins: Vec<u32>`

## Burg
`index` · `cell` · `name` · `culture_id` · `state_id: i32 (-1 neutral)` ·
`feature_id` · `is_capital` · `population` · `port: u32 (water-body id, 0
= none)` · `burg_type: String (Naval|Lake|Highland|River|Nomadic|Hunting|
Generic)` · `citadel/walls/plaza/temple/shanty: bool`

## Campaign
`name` · `start: u32` · `end: Option<u32>` (None = ongoing war) ·
`attacker/defender: Option<u32>` (wars only; historical campaigns leave both
None). Ongoing wars are shared objects pushed to both belligerents and feed
invasion-zone anchors.

## State
`index` · `name` · `culture_id` · `expansionism` · `capital_burg` ·
`cells_count` · `diplomacy: Vec<(i32, DiplomacyRelation)>` (row = this
state's stance toward other) · `campaigns: Vec<Campaign>` · `form: &'static str` ·
`form_name/full_name: String` · `state_type: CultureType` · `center_cell` ·
`area/rural_population/urban_population: f64` · `burgs_count: u32` ·
`neighbors: Vec<u32>` (includes 0)

## Province
`index` · `name` · `state_id` · `pole_cell` (anchor until fmg-geom) ·
`burgs: Vec<u32>` · `area` · `population`

## Religion
`index` · `name` · `religion_type: String (Organized|Heresy|Cult|Folk)` ·
`form` · `deity` · `culture_id` · `center_cell` · `color_index` ·
`cells_count` · `expansion: ReligionExpansion` · `expansionism` ·
`origins: Vec<u32>`

## Route
`index` · `kind: RouteKind` · `feature_id` · `cell_path: Vec<u32>` ·
`burgs: Vec<u32>`

## Regiment
`index` · `state_id: i32` · `cell` · `unit_type` · `troops: u32` · `attack`
· `defense`

## Marker
`index` · `cell` · `marker_type` · `icon` (stable key == marker_type)

## Zone
`index` · `zone_kind` · `name` · `cells: Vec<u32>`
