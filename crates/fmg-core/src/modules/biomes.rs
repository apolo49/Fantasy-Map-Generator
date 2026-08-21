//! Biome definitions (port of `modules/biomes.js`).
//!
//! The biome matrix and the `define` pass that assigns
//! [`Biome`](struct@Biome) ids to cells arrive later in Phase 1; this
//! module carries the data model.
//!
//! Decoupling note: the JavaScript `biomesData` rows also carry a hex
//! fill colour and relief icon density. Those are *rendering* concerns
//! and deliberately live outside the core; the renderer (Phase 3) will
//! key its palette off [`Biome`] ids.

/// Minimum height value that counts as land when scanning biomes.
pub const MIN_LAND_HEIGHT: u8 = 20;

/// One climate zone with its simulation economics (JS `biomesData`
/// entries minus their render-only colour/icon columns).
#[derive(Debug, Clone)]
pub struct Biome {
    /// Display name, e.g. `"Tropical Seasonal Forest"`.
    pub name: &'static str,
    /// Habitability rating in `0..=100` driving rural population.
    pub habitability: u8,
    /// Army movement cost across the biome.
    pub movement_cost: u16,
    /// Whether the biome is water; marine rows sit below sea level.
    pub is_water: bool,
}
