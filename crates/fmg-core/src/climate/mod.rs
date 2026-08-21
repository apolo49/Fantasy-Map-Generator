//! Physics-based climate simulation.
//!
//! Replaces the single-value temperature/precipitation columns with
//! monthly climate fields derived from first principles, following the
//! pipeline order of AutoBiomes (Fischer et al. 2020): insolation →
//! temperature → circulation/wind → moisture & precipitation →
//! classification. Seasonal framing follows the Indus Village Weather
//! model (Angourakis et al. 2025); grid-scale EMIC-style simplification
//! follows LeatherBee's "Climate Simulation for the Computationally
//! Limited" series.
//!
//! # Rendering boundary
//!
//! Purely logical data: numeric fields and classification enums only.

pub mod calendar;
pub mod circulation;
pub mod classification;
pub mod humidity;
pub mod solar;
